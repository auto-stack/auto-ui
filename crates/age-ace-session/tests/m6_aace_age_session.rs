//! PLAN-295 (M6 B6 · AGE 采用已发布 ABC 与实例执行许可): real-producer
//! integration tests gated explicitly by `M6_AACE_UI=1`.
//!
//! When `M6_AACE_UI=1`:
//! * Missing/corrupt prepared tools or artifacts fail closed immediately (no
//!   silent skip, no implicit `cargo`/`rustc` compilation, no RACE fallback).
//! * Execution permits are ALWAYS minted and revoked by the test host through
//!   `auto_host_runtime::service_authority::HostAuthorityRegistry` — NEVER
//!   fabricated from environment or test flags.
//!
//! Required environment variables when `M6_AACE_UI=1`:
//!   M5PS_TOOL                 `m5-project-session` executable
//!   M5PS_COMPONENT_FRONTEND   prepared `rules-age-component-v1` frontend dir
//!   M4CE_TOOL                 `m4-checked-events` executable
//!   M4CE_GEN1_DIR             prepared Gen1 directory (absolute path)
//!   M4CE_IDENTITY             `m4-checked-events prepare --out` identity JSON
//!   LANG_TREE                 sibling read-only `auto-lang` tree (for Panel & Counter fixtures)
//! Optional:
//!   M5PS_PACKAGE_FRONTEND     prepared `rules-age-package-v1` frontend dir
//!   M4CE_AGE_SAMPLE           Counter sample path (defaults to `$LANG_TREE/.../age-counter/main.at`)

use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use age_ace_session::m6_session::{
    AgeM6Arg, AgeM6Module, AgeM6RejectStage, AgeM6Session, M6AgeProducerConfig, M6_EVENT_BACKEND,
};
use age_ace_session::AgeSession;
use auto_host_runtime::service_authority::{
    HostAuthorityRegistry, PermitGrantRequest, PermitOperation, PermitScope, ServiceExecPermit,
};
use auto_host_runtime::service_diagnostic::{PublishIntent, ServiceTerminalKind};
use auto_host_runtime::service_session::{
    ReleaseOutcome, CONFIG_COMPONENT, CONFIG_ORDINARY, CONFIG_PACKAGE,
};

struct M6Env {
    m5ps_tool: PathBuf,
    m5ps_component_frontend: PathBuf,
    m5ps_package_frontend: Option<PathBuf>,
    m4ce_tool: PathBuf,
    m4ce_gen1: PathBuf,
    m4ce_identity: PathBuf,
    panel_g1: String,
    panel_g2_bad: String,
    panel_g3_repaired: String,
    counter: String,
    scratch: PathBuf,
}

impl Drop for M6Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.scratch);
    }
}

fn require_env(name: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| panic!("PREPARATION MISSING: M6_AACE_UI=1 requires {name}"))
}

fn assert_outside_tests_dir(path: &Path, label: &str) {
    let tests_dir = format!("{}/tests/", env!("CARGO_MANIFEST_DIR"));
    let s = path.display().to_string();
    assert!(
        !s.starts_with(&tests_dir),
        "{label} must come from outside {tests_dir}, got {s}"
    );
}

fn load_env(test: &str) -> Option<M6Env> {
    if std::env::var("M6_AACE_UI").ok().as_deref() != Some("1") {
        eprintln!("M6_AACE_UI is not 1: real M6 AACE AGE suite not exercised ({test})");
        return None;
    }
    let m5ps_tool = PathBuf::from(require_env("M5PS_TOOL"));
    let m5ps_component_frontend = PathBuf::from(
        std::env::var("M5PS_COMPONENT_FRONTEND")
            .ok()
            .filter(|v| !v.is_empty())
            .or_else(|| {
                std::env::var("M5PS_FRONTEND")
                    .ok()
                    .filter(|v| !v.is_empty())
            })
            .unwrap_or_else(|| {
                panic!("PREPARATION MISSING: M6_AACE_UI=1 requires M5PS_COMPONENT_FRONTEND")
            }),
    );
    let m5ps_package_frontend = std::env::var("M5PS_PACKAGE_FRONTEND")
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let m4ce_tool = PathBuf::from(require_env("M4CE_TOOL"));
    let m4ce_gen1 = PathBuf::from(require_env("M4CE_GEN1_DIR"));
    let m4ce_identity = PathBuf::from(require_env("M4CE_IDENTITY"));
    let lang_tree = PathBuf::from(require_env("LANG_TREE"));

    assert!(
        m5ps_tool.is_file(),
        "PREPARATION MISSING: M5PS_TOOL not a file: {}",
        m5ps_tool.display()
    );
    assert!(
        m4ce_tool.is_file(),
        "PREPARATION MISSING: M4CE_TOOL not a file: {}",
        m4ce_tool.display()
    );
    assert!(
        m4ce_gen1.is_absolute() && m4ce_gen1.join("compile.manifest").is_file(),
        "PREPARATION MISSING: invalid M4CE_GEN1_DIR: {}",
        m4ce_gen1.display()
    );

    let panel_dir = lang_tree.join("tests/aac-syntax/examples/m5-host-session/fixtures/panel");
    let panel_g1_path = panel_dir.join("gen1_good.at");
    let panel_g2_path = panel_dir.join("gen2_bad_swapped.at");
    let panel_g3_path = panel_dir.join("gen3_repaired.at");
    let counter_path = std::env::var("M4CE_AGE_SAMPLE")
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            lang_tree
                .join("tests/aac-syntax/examples/m4-checked-events/samples/age-counter/main.at")
        });

    assert_outside_tests_dir(&panel_g1_path, "panel gen1_good.at");
    assert_outside_tests_dir(&counter_path, "age-counter/main.at");

    let panel_g1 = std::fs::read_to_string(&panel_g1_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", panel_g1_path.display()));
    let panel_g2_bad = std::fs::read_to_string(&panel_g2_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", panel_g2_path.display()));
    let panel_g3_repaired = std::fs::read_to_string(&panel_g3_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", panel_g3_path.display()));
    let counter = std::fs::read_to_string(&counter_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", counter_path.display()));

    let unique = format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let scratch = std::env::temp_dir().join(format!("ui295-{test}-{unique}"));
    std::fs::create_dir_all(&scratch).unwrap();

    Some(M6Env {
        m5ps_tool,
        m5ps_component_frontend,
        m5ps_package_frontend,
        m4ce_tool,
        m4ce_gen1,
        m4ce_identity,
        panel_g1,
        panel_g2_bad,
        panel_g3_repaired,
        counter,
        scratch,
    })
}

impl M6Env {
    fn component_config(&self, sub: &str) -> M6AgeProducerConfig {
        M6AgeProducerConfig::new(
            &self.m5ps_tool,
            &self.m5ps_component_frontend,
            CONFIG_COMPONENT,
            &self.m4ce_tool,
            &self.m4ce_gen1,
            &self.m4ce_identity,
            self.scratch.join(sub),
        )
        .expect("verified M6 component producer config")
    }
}

/// Host-side helper: mints a real PLAN-1478 `ServiceExecPermit` strictly
/// through `HostAuthorityRegistry` bound to the session's live `SessionIdentity`.
fn host_mint_permit(
    registry: &HostAuthorityRegistry,
    session: &AgeM6Session,
    instance_id: &str,
) -> ServiceExecPermit {
    let req = session
        .permit_grant_request(instance_id)
        .expect("build permit grant request");
    registry.grant(req).expect("host registry grant permit")
}

fn timed<T>(test: &str, started: Instant, body: impl FnOnce() -> T) -> T {
    let out = body();
    let secs = started.elapsed().as_secs_f64();
    eprintln!("ui295 {test}: {secs:.3}s (profile: dev/test)");
    assert!(
        secs <= 10.0,
        "{test} exceeded the 10.000s new-case wall-time gate: {secs:.3}s"
    );
    out
}

// ---------------------------------------------------------------------------
// V-01 / AC-01: Real Panel dual-instance isolation, ABC digest equality,
//               0 external spawns per event, 0 local RACE compiles
// ---------------------------------------------------------------------------

#[test]
fn ui295_v01_panel_dual_instance_published_abc_and_zero_spawns() {
    let started = Instant::now();
    let Some(env) = load_env("v01-panel") else {
        return;
    };
    timed(
        "ui295_v01_panel_dual_instance_published_abc_and_zero_spawns",
        started,
        || {
            let mut session = AgeSession::open_m6(
                env.component_config("panel"),
                "ui295-panel",
                "Panel",
                &env.panel_g1,
                &["panel-a", "panel-b"],
            )
            .expect("open_m6 Panel");

            assert_eq!(session.event_backend(), M6_EVENT_BACKEND);
            assert_eq!(session.body_generation(), 1);
            assert_eq!(session.published_abc_blake3(), session.loaded_abc_blake3());
            assert_eq!(session.published_abc_blake3().len(), 64);
            assert_eq!(session.active_m5ps_snapshot().len(), 64);
            assert_eq!(session.active_m4ce_snapshot().len(), 64);
            assert_ne!(
                session.active_m5ps_snapshot(),
                session.active_m4ce_snapshot(),
                "M5PS/1 and M4CE/1 snapshots use independent protocol formulas"
            );

            // Both instances start at [0, 0, 0].
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![0, 0, 0]);
            assert_eq!(session.observe_i32("panel-b").unwrap(), vec![0, 0, 0]);

            // Host mints a real PLAN-1478 permit for panel-a.
            let registry = HostAuthorityRegistry::new();
            let permit_a = host_mint_permit(&registry, &session, "panel-a");
            let ticket_a = session.dispatch_ticket("panel-a").unwrap();

            // Dispatch Add(7) -> [7, 0, 7]; Panel B stays [0, 0, 0].
            let r1 = session
                .dispatch_event(&registry, &permit_a, &ticket_a, "Add", &[AgeM6Arg::Int(7)])
                .expect("Add(7) on panel-a");
            assert_eq!(r1.globals_i32, vec![7, 0, 7]);
            assert_eq!(r1.abc_blake3, session.published_abc_blake3());
            assert_eq!(r1.export_def_id, "d142");
            assert!(r1.av_execution_seq > 0);
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![7, 0, 7]);
            assert_eq!(session.observe_i32("panel-b").unwrap(), vec![0, 0, 0]);

            // Dispatch Add(5) -> [12, 0, 5]; Panel B still [0, 0, 0].
            let r2 = session
                .dispatch_event(&registry, &permit_a, &ticket_a, "Add", &[AgeM6Arg::Int(5)])
                .expect("Add(5) on panel-a");
            assert_eq!(r2.globals_i32, vec![12, 0, 5]);
            assert_eq!(r2.abc_blake3, session.published_abc_blake3());
            assert!(r2.av_execution_seq > r1.av_execution_seq);
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![12, 0, 5]);
            assert_eq!(session.observe_i32("panel-b").unwrap(), vec![0, 0, 0]);

            // Verify exact dispatch counts, 0 external spawns on dispatch, 0 local compiles.
            assert_eq!(session.instance_dispatch_count("panel-a"), 2);
            assert_eq!(session.inprocess_instance_dispatch_count("panel-a"), 2);
            assert_eq!(session.instance_dispatch_count("panel-b"), 0);
            assert_eq!(session.inprocess_instance_dispatch_count("panel-b"), 0);
            let m = session.metrics();
            assert_eq!(m.inprocess_dispatches, 2);
            assert_eq!(m.external_process_spawns_on_dispatch, 0);
            assert_eq!(m.local_race_compiles, 0);
            assert_eq!(m.m5ps_checks_executed, 1);
            assert_eq!(m.m4ce_checks_executed, 1);
            assert_eq!(m.published_abc_blake3, m.loaded_abc_blake3);

            let close = session.close().expect("close");
            assert!(close.released_internal_hold && close.closed_remote_session);
            assert_eq!(close.live_instances_after_close, 0);
            assert_eq!(close.active_call_leases_after_close, 0);
            assert!(session.m5ps_stats().unwrap().is_zero_resources());
            let rep = session.shutdown().unwrap();
            assert_eq!(rep.exit_code, Some(0));
            assert!(rep.reaped_process_tree);
        },
    );
}

#[test]
fn ui295_v01_counter_zero_arg_reset_requires_ticket_and_permit() {
    let started = Instant::now();
    let Some(env) = load_env("v01-counter") else {
        return;
    };
    timed(
        "ui295_v01_counter_zero_arg_reset_requires_ticket_and_permit",
        started,
        || {
            let mut session = AgeSession::open_m6(
                env.component_config("counter"),
                "ui295-counter",
                "Counter",
                &env.counter,
                &["counter-a", "counter-b"],
            )
            .expect("open_m6 Counter");

            let registry = HostAuthorityRegistry::new();
            let permit_a = host_mint_permit(&registry, &session, "counter-a");
            let ticket_a = session.dispatch_ticket("counter-a").unwrap();

            let r1 = session
                .dispatch_event(&registry, &permit_a, &ticket_a, "Add", &[AgeM6Arg::Int(7)])
                .unwrap();
            assert_eq!(r1.globals_i32, vec![7, 7]);
            let r2 = session
                .dispatch_event(&registry, &permit_a, &ticket_a, "Add", &[AgeM6Arg::Int(5)])
                .unwrap();
            assert_eq!(r2.globals_i32, vec![12, 5]);
            assert_eq!(session.observe_i32("counter-b").unwrap(), vec![0, 0]);

            // Zero-arg supported send `Reset` MUST check its ticket!
            let mut bad_ticket = ticket_a.clone();
            bad_ticket.body_generation = 99;
            let err = session
                .enqueue_unit_event(&bad_ticket, "Reset")
                .unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::PreEnqueue);
            assert_eq!(err.code, "age.m6.dispatch-stale-generation");
            assert_eq!(session.metrics().enqueued_events, 2);
            assert_eq!(session.observe_i32("counter-a").unwrap(), vec![12, 5]);

            // Unsupported lifecycle message `Tick` explicitly classified & rejected pre-enqueue.
            let err = session.enqueue_unit_event(&ticket_a, "Tick").unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::PreEnqueue);
            assert_eq!(err.code, "age.m6.message-unsupported-lifecycle");
            assert_eq!(session.metrics().enqueued_events, 2);

            // Valid ticket + real PLAN-1478 permit -> zero-arg Reset executes in-process.
            let r3 = session
                .dispatch_unit_event(&registry, &permit_a, &ticket_a, "Reset")
                .unwrap();
            assert_eq!(r3.globals_i32, vec![0, 0]);
            assert_eq!(r3.abc_blake3, session.published_abc_blake3());
            assert_eq!(session.metrics().inprocess_dispatches, 3);
            assert_eq!(session.metrics().external_process_spawns_on_dispatch, 0);
            assert_eq!(session.metrics().local_race_compiles, 0);

            session.close().unwrap();
            assert!(session.m5ps_stats().unwrap().is_zero_resources());
            let rep = session.shutdown().unwrap();
            assert_eq!(rep.exit_code, Some(0));
        },
    );
}

// ---------------------------------------------------------------------------
// V-02 / AC-02: Provenance tamper, missing ABC, old payload injection,
//               pre-enqueue rejection stages, hold without permit, revocation
// ---------------------------------------------------------------------------

#[test]
fn ui295_v02_payload_provenance_tamper_missing_abc_and_old_payload_rejected() {
    let started = Instant::now();
    let Some(env) = load_env("v02-payload") else {
        return;
    };
    timed(
        "ui295_v02_payload_provenance_tamper_missing_abc_and_old_payload_rejected",
        started,
        || {
            let mut session = AgeSession::open_m6(
                env.component_config("payload"),
                "ui295-payload",
                "Panel",
                &env.panel_g1,
                &["panel-a"],
            )
            .expect("open_m6 Panel");

            let registry = HostAuthorityRegistry::new();
            let permit_a = host_mint_permit(&registry, &session, "panel-a");
            let ticket_a = session.dispatch_ticket("panel-a").unwrap();
            session
                .dispatch_event(&registry, &permit_a, &ticket_a, "Add", &[AgeM6Arg::Int(7)])
                .unwrap();
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![7, 0, 7]);

            // Obtain a REAL M4CE/1 response from m4-checked-events for candidate gen 2.
            let modules_g2 = vec![AgeM6Module::new("main", 2, 1, &env.panel_g1)];
            let (expected_g2, real_resp) = session
                .probe_raw_m4ce_for_modules(modules_g2.clone(), 2, "probe-g2-req", "probe-inst-2")
                .expect("probe real M4CE/1 response");
            assert_eq!(real_resp["status"].as_str(), Some("ok"));

            // Sanity: untampered real response passes verification & admission.
            let ok_cand = session
                .verify_and_reject_or_admit_m4ce_json(&expected_g2, &real_resp)
                .expect("untampered real response must admit");
            assert_eq!(ok_cand.published_abc_blake3, ok_cand.unit.abc_blake3());

            // 1. Same-length byte swap in source (`.Add(7)` -> `.Add(8)`, identical byte len!).
            let swapped_src = env.panel_g1.replace(".Add(7)", ".Add(8)");
            assert_eq!(swapped_src.len(), env.panel_g1.len());
            let mut expected_swapped = expected_g2.clone();
            expected_swapped.modules = vec![AgeM6Module::new("main", 2, 1, swapped_src)];
            expected_swapped.expected_m4ce_snapshot =
                age_ace_session::m6_session::compute_m4ce_snapshot_digest(
                    &expected_swapped.modules,
                    2,
                );
            let err = session
                .verify_and_reject_or_admit_m4ce_json(&expected_swapped, &real_resp)
                .err()
                .expect("same-length byte swap must be rejected");
            assert_eq!(err.stage, AgeM6RejectStage::Verification);
            assert_eq!(err.code, "age.m6.m4ce-snapshot-mismatch");

            // 2. Wrong file version in echoed files[].
            let mut wrong_ver = real_resp.clone();
            wrong_ver["files"][0]["version"] = serde_json::json!(99);
            let err = session
                .verify_and_reject_or_admit_m4ce_json(&expected_g2, &wrong_ver)
                .err()
                .expect("wrong version must be rejected");
            assert_eq!(err.code, "age.m6.m4ce-file-version-or-bytes-mismatch");

            // 3. Wrong snapshot digest.
            let mut wrong_digest = real_resp.clone();
            wrong_digest["snapshot"] = serde_json::json!("0".repeat(64));
            let err = session
                .verify_and_reject_or_admit_m4ce_json(&expected_g2, &wrong_digest)
                .err()
                .expect("wrong digest must be rejected");
            assert_eq!(err.code, "age.m6.m4ce-snapshot-mismatch");

            // 4. Wrong instance.
            let mut wrong_inst = real_resp.clone();
            wrong_inst["instance"] = serde_json::json!("other-instance");
            let err = session
                .verify_and_reject_or_admit_m4ce_json(&expected_g2, &wrong_inst)
                .err()
                .expect("wrong instance must be rejected");
            assert_eq!(err.code, "age.m6.m4ce-instance-mismatch");

            // 4b. Wrong publisher identity (compiler digest tampered).
            let mut wrong_pub = real_resp.clone();
            wrong_pub["identity"]["compiler"] = serde_json::json!("f".repeat(64));
            let err = session
                .verify_and_reject_or_admit_m4ce_json(&expected_g2, &wrong_pub)
                .err()
                .expect("wrong publisher identity must be rejected");
            assert_eq!(err.code, "age.m6.m4ce-identity-mismatch");

            // 5. Missing ABC / check-only payload (both missing publication & status=failed).
            let mut no_pub = real_resp.clone();
            no_pub.as_object_mut().unwrap().remove("publication");
            let err = session
                .verify_and_reject_or_admit_m4ce_json(&expected_g2, &no_pub)
                .err()
                .expect("missing publication must be rejected");
            assert_eq!(err.code, "age.m6.publication-missing");

            let mut check_only = real_resp.clone();
            check_only["publication"]["status"] = serde_json::json!("failed");
            check_only["publication"]["abc_hex"] = serde_json::Value::Null;
            let err = session
                .verify_and_reject_or_admit_m4ce_json(&expected_g2, &check_only)
                .err()
                .expect("check-only failed publication must be rejected");
            assert_eq!(err.code, "age.m6.publication-not-ok");

            // 6. Partial echo (missing result.messages).
            let mut partial = real_resp.clone();
            partial["result"]
                .as_object_mut()
                .unwrap()
                .remove("messages");
            let err = session
                .verify_and_reject_or_admit_m4ce_json(&expected_g2, &partial)
                .err()
                .expect("partial echo must be rejected");
            assert_eq!(err.code, "age.m6.m4ce-partial-echo");

            // 7. Valid payload from ANOTHER request injected into a newer request.
            let mut expected_other_req = expected_g2.clone();
            expected_other_req.request_id = "probe-g3-different-req".to_string();
            let err = session
                .verify_and_reject_or_admit_m4ce_json(&expected_other_req, &real_resp)
                .err()
                .expect("valid payload from another request must be rejected");
            assert_eq!(err.code, "age.m6.m4ce-request-mismatch");

            // 8. Corrupted ABC hex bytes rejected at PLAN-1476 admission.
            let mut bad_abc = real_resp.clone();
            let orig_hex = bad_abc["publication"]["abc_hex"]
                .as_str()
                .unwrap()
                .to_owned();
            let flipped = format!(
                "{}{}",
                if orig_hex.starts_with("00") {
                    "ff"
                } else {
                    "00"
                },
                &orig_hex[2..]
            );
            bad_abc["publication"]["abc_hex"] = serde_json::json!(flipped);
            let err = session
                .verify_and_reject_or_admit_m4ce_json(&expected_g2, &bad_abc)
                .err()
                .expect("corrupted ABC must be rejected");
            assert_eq!(err.stage, AgeM6RejectStage::Verification);

            // Live instance state & active generation completely untouched!
            assert_eq!(session.body_generation(), 1);
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![7, 0, 7]);
            assert_eq!(session.metrics().inprocess_dispatches, 1);

            session.close().unwrap();
            assert!(session.m5ps_stats().unwrap().is_zero_resources());
            let rep = session.shutdown().unwrap();
            assert_eq!(rep.exit_code, Some(0));
        },
    );
}

#[test]
fn ui295_v02_pre_enqueue_and_authority_revocation_stages() {
    let started = Instant::now();
    let Some(env) = load_env("v02-gates") else {
        return;
    };
    timed(
        "ui295_v02_pre_enqueue_and_authority_revocation_stages",
        started,
        || {
            let mut session = AgeSession::open_m6(
                env.component_config("gates"),
                "ui295-gates",
                "Panel",
                &env.panel_g1,
                &["panel-a", "panel-b"],
            )
            .expect("open_m6 Panel");

            let registry = HostAuthorityRegistry::new();
            let permit_a = host_mint_permit(&registry, &session, "panel-a");
            let permit_b = host_mint_permit(&registry, &session, "panel-b");
            let ticket_a = session.dispatch_ticket("panel-a").unwrap();

            session
                .dispatch_event(&registry, &permit_a, &ticket_a, "Add", &[AgeM6Arg::Int(7)])
                .unwrap();
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![7, 0, 7]);
            let enqueued_before = session.metrics().enqueued_events;
            let dispatches_before = session.metrics().inprocess_dispatches;

            // --- Part A: Pre-enqueue rejections MUST produce 0 enqueued & 0 dispatches ---
            let pre_cases: Vec<(&str, Vec<AgeM6Arg>, &str)> = vec![
                ("NoSuch", vec![AgeM6Arg::Int(1)], "age.m6.message-unknown"),
                ("Add", vec![], "age.m6.arity-mismatch"),
                (
                    "Add",
                    vec![AgeM6Arg::Int(1), AgeM6Arg::Int(2)],
                    "age.m6.arity-mismatch",
                ),
                (
                    "Add",
                    vec![AgeM6Arg::Str("7".into())],
                    "age.m6.type-mismatch",
                ),
                ("Add", vec![AgeM6Arg::Bool(true)], "age.m6.type-mismatch"),
                (
                    "Add",
                    vec![AgeM6Arg::Int64(i64::MAX)],
                    "age.m6.int-out-of-range",
                ),
                (
                    "SelectDay",
                    vec![AgeM6Arg::Str("mon".into()), AgeM6Arg::Int(1)],
                    "age.m6.message-unsupported-runtime-arg",
                ),
            ];
            for (msg, args, want_code) in pre_cases {
                let err = session
                    .dispatch_event(&registry, &permit_a, &ticket_a, msg, &args)
                    .unwrap_err();
                assert_eq!(err.stage, AgeM6RejectStage::PreEnqueue, "{msg}: {err}");
                assert_eq!(err.code, want_code, "{msg}: {err}");
                assert_eq!(
                    session.metrics().enqueued_events,
                    enqueued_before,
                    "pre-enqueue rejection `{msg}` must enqueue 0 events"
                );
                assert_eq!(session.metrics().inprocess_dispatches, dispatches_before);
                assert_eq!(session.observe_i32("panel-a").unwrap(), vec![7, 0, 7]);
            }

            // Wrong receiver instance rejected pre-enqueue with 0 enqueued.
            let mut ghost_ticket = ticket_a.clone();
            ghost_ticket.instance_id = "panel-missing".to_string();
            let err = session
                .enqueue_event(&ghost_ticket, "Add", &[AgeM6Arg::Int(1)])
                .unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::PreEnqueue);
            assert_eq!(err.code, "age.m6.instance-unknown");
            assert_eq!(session.metrics().enqueued_events, enqueued_before);

            // --- Part B: Hold without permit + wrong-op/foreign/wrong-instance permits ---
            // Holding & reading an M5PS/1 result NEVER grants execution authority.
            let hold = session.hold_published_result().expect("hold M5PS result");
            let held_env = session.read_hold(&hold).expect("read held result");
            assert_eq!(held_env.terminal, ServiceTerminalKind::Success);

            // 1. Foreign registry permit rejected in-flight (0 executions/commits).
            let foreign_registry = HostAuthorityRegistry::new();
            let foreign_permit = host_mint_permit(&foreign_registry, &session, "panel-a");
            let err = session
                .dispatch_event(
                    &registry,
                    &foreign_permit,
                    &ticket_a,
                    "Add",
                    &[AgeM6Arg::Int(1)],
                )
                .unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::InFlight);
            assert_eq!(err.code, "authority.foreign-registry");
            assert_eq!(session.metrics().inprocess_dispatches, dispatches_before);
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![7, 0, 7]);

            // 2. CompileTimeEval permit rejected in-flight (cannot authorize runtime dispatch!).
            let id = session.session_identity().unwrap();
            let ct_permit = registry
                .grant(PermitGrantRequest::new(PermitScope {
                    holder: id.owner.clone(),
                    operation: PermitOperation::CompileTimeEval,
                    impl_choice: id.impl_choice,
                    connection_gen: id.connection_gen,
                    session_id: format!("{}:{}", id.owner, id.wire_token),
                    open_gen: session.open_gen(),
                    instance_id: "panel-a".into(),
                    source_snapshot_hash: session.active_m4ce_snapshot().to_string(),
                    published_result_gen: session.body_generation(),
                    candidate_artifact_digest: None,
                }))
                .unwrap();
            let err = session
                .dispatch_event(&registry, &ct_permit, &ticket_a, "Add", &[AgeM6Arg::Int(1)])
                .unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::InFlight);
            assert_eq!(err.code, "authority.operation-mismatch");
            assert_eq!(session.metrics().inprocess_dispatches, dispatches_before);

            // 3. Wrong-instance permit (`panel-b`'s permit used for `panel-a`) rejected in-flight.
            let err = session
                .dispatch_event(&registry, &permit_b, &ticket_a, "Add", &[AgeM6Arg::Int(1)])
                .unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::InFlight);
            assert_eq!(err.code, "authority.instance-mismatch");
            assert_eq!(session.metrics().inprocess_dispatches, dispatches_before);

            // --- Part C: Explicit permit revocation rejects in-flight with 0 commits ---
            assert!(registry.revoke(permit_a.permit_id(), "ui295-revoked"));
            let err = session
                .dispatch_event(&registry, &permit_a, &ticket_a, "Add", &[AgeM6Arg::Int(1)])
                .unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::InFlight);
            assert_eq!(err.code, "authority.revoked");
            assert_eq!(session.metrics().inprocess_dispatches, dispatches_before);
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![7, 0, 7]);
            assert_eq!(session.observe_i32("panel-b").unwrap(), vec![0, 0, 0]);

            // Release hold, close, verify zero resources.
            assert!(matches!(
                hold.release().unwrap(),
                ReleaseOutcome::RemoteReleased { .. }
            ));
            session.close().unwrap();
            assert!(session.m5ps_stats().unwrap().is_zero_resources());
            let rep = session.shutdown().unwrap();
            assert_eq!(rep.exit_code, Some(0));
        },
    );
}

// ---------------------------------------------------------------------------
// V-03 / AC-03: Bad edit keeps old (while permit valid), repaired swap changes
//               handler behavior, old tickets invalid, queued-then-revoked,
//               disconnect/reconnect, instance reuse, late close, zero resources
// ---------------------------------------------------------------------------

#[test]
fn ui295_v03_bad_edit_keeps_old_repaired_swaps_and_invalidates_old_ticket() {
    let started = Instant::now();
    let Some(env) = load_env("v03-swap") else {
        return;
    };
    timed(
        "ui295_v03_bad_edit_keeps_old_repaired_swaps_and_invalidates_old_ticket",
        started,
        || {
            let mut session = AgeSession::open_m6(
                env.component_config("swap"),
                "ui295-swap",
                "Panel",
                &env.panel_g1,
                &["panel-a", "panel-b"],
            )
            .expect("open_m6 Panel");

            let registry = HostAuthorityRegistry::new();
            let gen1_permit_a = host_mint_permit(&registry, &session, "panel-a");
            let gen1_permit_b_unrevoked = host_mint_permit(&registry, &session, "panel-b");
            let gen1_ticket_a = session.dispatch_ticket("panel-a").unwrap();
            let gen1_abc = session.published_abc_blake3().to_string();

            session
                .dispatch_event(
                    &registry,
                    &gen1_permit_a,
                    &gen1_ticket_a,
                    "Add",
                    &[AgeM6Arg::Int(7)],
                )
                .unwrap();
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![7, 0, 7]);

            // Bad edit (`gen2_bad_swapped.at`): publishes diagnostics while keeping Gen 1 live!
            let bad_err = session
                .update_module("main", &env.panel_g2_bad)
                .unwrap_err();
            assert_eq!(bad_err.stage, AgeM6RejectStage::Verification);
            assert_eq!(bad_err.code, "age.m6.m5ps-source-diagnostics");
            let diag_env = bad_err
                .diagnostics
                .expect("bad edit must carry published diagnostics");
            assert_eq!(diag_env.terminal, ServiceTerminalKind::SourceDiagnostic);
            assert_eq!(diag_env.publish_intent, PublishIntent::PublishDiagnostics);
            assert_eq!(diag_env.diagnostics.len(), 2);
            assert!(diag_env
                .diagnostics
                .iter()
                .all(|d| d.code == "source.type-mismatch"));
            assert_eq!(session.body_generation(), 1);
            assert_eq!(session.loaded_abc_blake3(), gen1_abc);

            // Old instance continues working ONLY while its original permit remains valid.
            let r_still_ok = session
                .dispatch_event(
                    &registry,
                    &gen1_permit_a,
                    &gen1_ticket_a,
                    "Add",
                    &[AgeM6Arg::Int(5)],
                )
                .expect("old gen continues while original permit is valid");
            assert_eq!(r_still_ok.globals_i32, vec![12, 0, 5]);
            assert_eq!(session.observe_i32("panel-b").unwrap(), vec![0, 0, 0]);

            // Once original permit is revoked, old instance stops immediately.
            assert!(registry.revoke(gen1_permit_a.permit_id(), "revoke-old-after-bad-edit"));
            let rev_err = session
                .dispatch_event(
                    &registry,
                    &gen1_permit_a,
                    &gen1_ticket_a,
                    "Add",
                    &[AgeM6Arg::Int(1)],
                )
                .unwrap_err();
            assert_eq!(rev_err.stage, AgeM6RejectStage::InFlight);
            assert_eq!(rev_err.code, "authority.revoked");
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![12, 0, 5]);

            // Repaired edit (`gen3_repaired.at`): `.Add(delta)` changes behavior to `.count += delta + 1`.
            // Freeze independent expected state BEFORE running!
            let expected_after_add_5 = vec![6, 0, 5];
            let expected_after_add_4 = vec![11, 0, 4];

            let gen2_tickets = session
                .update_module("main", &env.panel_g3_repaired)
                .expect("repaired edit atomically swaps generation");
            assert_eq!(session.body_generation(), 2);
            assert_eq!(session.published_abc_blake3(), session.loaded_abc_blake3());
            assert_ne!(
                session.published_abc_blake3(),
                gen1_abc,
                "repaired handler changes published ABC digest"
            );
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![0, 0, 0]);
            assert_eq!(session.observe_i32("panel-b").unwrap(), vec![0, 0, 0]);

            // Old Gen 1 ticket MUST be rejected before enqueue!
            let stale_err = session
                .enqueue_event(&gen1_ticket_a, "Add", &[AgeM6Arg::Int(5)])
                .unwrap_err();
            assert_eq!(stale_err.stage, AgeM6RejectStage::PreEnqueue);
            assert_eq!(stale_err.code, "age.m6.dispatch-stale-generation");

            // Unrevoked Gen 1 permit MUST also be rejected on Gen 2!
            let gen2_ticket_b = &gen2_tickets["panel-b"];
            let old_permit_err = session
                .dispatch_event(
                    &registry,
                    &gen1_permit_b_unrevoked,
                    gen2_ticket_b,
                    "Add",
                    &[AgeM6Arg::Int(5)],
                )
                .unwrap_err();
            assert_eq!(old_permit_err.stage, AgeM6RejectStage::InFlight);
            assert!(
                old_permit_err.code == "authority.snapshot-mismatch"
                    || old_permit_err.code == "authority.published-gen-mismatch",
                "unexpected error: {old_permit_err}"
            );
            assert_eq!(session.observe_i32("panel-b").unwrap(), vec![0, 0, 0]);

            // Fresh Gen 2 permit + ticket observes the new handler behavior.
            let gen2_permit_a = host_mint_permit(&registry, &session, "panel-a");
            let gen2_ticket_a = &gen2_tickets["panel-a"];
            let r_new_1 = session
                .dispatch_event(
                    &registry,
                    &gen2_permit_a,
                    gen2_ticket_a,
                    "Add",
                    &[AgeM6Arg::Int(5)],
                )
                .unwrap();
            assert_eq!(r_new_1.globals_i32, expected_after_add_5);
            assert_eq!(r_new_1.abc_blake3, session.published_abc_blake3());

            let r_new_2 = session
                .dispatch_event(
                    &registry,
                    &gen2_permit_a,
                    gen2_ticket_a,
                    "Add",
                    &[AgeM6Arg::Int(4)],
                )
                .unwrap();
            assert_eq!(r_new_2.globals_i32, expected_after_add_4);
            assert_eq!(session.observe_i32("panel-b").unwrap(), vec![0, 0, 0]);
            assert_eq!(session.metrics().external_process_spawns_on_dispatch, 0);
            assert_eq!(session.metrics().local_race_compiles, 0);

            session.close().unwrap();
            assert!(session.m5ps_stats().unwrap().is_zero_resources());
            let rep = session.shutdown().unwrap();
            assert_eq!(rep.exit_code, Some(0));
        },
    );
}

#[test]
fn ui295_v03_queued_then_revoked_and_queued_across_swap_rejected() {
    let started = Instant::now();
    let Some(env) = load_env("v03-queue") else {
        return;
    };
    timed(
        "ui295_v03_queued_then_revoked_and_queued_across_swap_rejected",
        started,
        || {
            let mut session = AgeSession::open_m6(
                env.component_config("queue"),
                "ui295-queue",
                "Panel",
                &env.panel_g1,
                &["panel-a"],
            )
            .expect("open_m6 Panel");

            let registry = HostAuthorityRegistry::new();
            let permit_g1 = host_mint_permit(&registry, &session, "panel-a");
            let ticket_g1 = session.dispatch_ticket("panel-a").unwrap();

            session
                .dispatch_event(
                    &registry,
                    &permit_g1,
                    &ticket_g1,
                    "Add",
                    &[AgeM6Arg::Int(7)],
                )
                .unwrap();
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![7, 0, 7]);

            // 1. Enqueue while permit is valid, revoke BEFORE dequeue -> 0 executions/commits!
            let qid = session
                .enqueue_event(&ticket_g1, "Add", &[AgeM6Arg::Int(3)])
                .expect("enqueue Add(3)");
            assert!(qid >= 2);
            assert_eq!(session.metrics().pending_queue_len, 1);
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![7, 0, 7]);

            assert!(registry.revoke(permit_g1.permit_id(), "revoked-while-queued"));
            let err = session.dispatch_next(&registry, &permit_g1).unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::InFlight);
            assert_eq!(err.code, "authority.revoked");
            assert_eq!(session.metrics().inprocess_dispatches, 1);
            assert_eq!(session.metrics().pending_queue_len, 0);
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![7, 0, 7]);

            // 2. Enqueue on Gen 1, then swap to Gen 2 -> queued old-gen event rejected on dequeue!
            session
                .enqueue_event(&ticket_g1, "Add", &[AgeM6Arg::Int(2)])
                .expect("enqueue Add(2) on Gen 1");
            assert_eq!(session.metrics().pending_queue_len, 1);

            let _tickets_g2 = session
                .update_module("main", &env.panel_g3_repaired)
                .expect("swap to Gen 2");
            let permit_g2 = host_mint_permit(&registry, &session, "panel-a");
            let err = session.dispatch_next(&registry, &permit_g2).unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::InFlight);
            assert_eq!(err.code, "age.m6.in-flight-stale-generation");
            assert_eq!(session.metrics().inprocess_dispatches, 1);
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![0, 0, 0]);

            session.close().unwrap();
            assert!(session.m5ps_stats().unwrap().is_zero_resources());
            let rep = session.shutdown().unwrap();
            assert_eq!(rep.exit_code, Some(0));
        },
    );
}

#[test]
fn ui295_v03_disconnect_reconnect_instance_reuse_late_close_and_zero_resources() {
    let started = Instant::now();
    let Some(env) = load_env("v03-lifecycle") else {
        return;
    };
    timed(
        "ui295_v03_disconnect_reconnect_instance_reuse_late_close_and_zero_resources",
        started,
        || {
            let mut session = AgeSession::open_m6(
                env.component_config("lifecycle"),
                "ui295-lifecycle",
                "Panel",
                &env.panel_g1,
                &["panel-a"],
            )
            .expect("open_m6 Panel");

            let registry = HostAuthorityRegistry::new();
            let conn1 = session.connection_gen();
            let hold_conn1 = session.hold_published_result().expect("hold on conn1");
            let permit_conn1 = host_mint_permit(&registry, &session, "panel-a");
            let ticket_epoch1 = session.dispatch_ticket("panel-a").unwrap();

            session
                .dispatch_event(
                    &registry,
                    &permit_conn1,
                    &ticket_epoch1,
                    "Add",
                    &[AgeM6Arg::Int(7)],
                )
                .unwrap();
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![7, 0, 7]);

            // Same-name instance reuse: enqueue on epoch1, recreate `"panel-a"` -> epoch2.
            session
                .enqueue_event(&ticket_epoch1, "Add", &[AgeM6Arg::Int(1)])
                .unwrap();
            let ticket_epoch2 = session
                .recreate_instance("panel-a")
                .expect("recreate same-name instance");
            assert!(ticket_epoch2.instance_epoch > ticket_epoch1.instance_epoch);
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![0, 0, 0]);

            // Old epoch queued event rejected in-flight; old ticket rejected pre-enqueue.
            let err = session.dispatch_next(&registry, &permit_conn1).unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::InFlight);
            assert_eq!(err.code, "age.m6.in-flight-stale-instance");
            let err = session
                .enqueue_event(&ticket_epoch1, "Add", &[AgeM6Arg::Int(1)])
                .unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::PreEnqueue);
            assert_eq!(err.code, "age.m6.dispatch-stale-instance");

            // Fresh epoch2 ticket on reused `"panel-a"` succeeds.
            session
                .dispatch_event(
                    &registry,
                    &permit_conn1,
                    &ticket_epoch2,
                    "Add",
                    &[AgeM6Arg::Int(4)],
                )
                .unwrap();
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![4, 0, 4]);

            // Disconnect + Reconnect: enqueue on conn1, reconnect -> conn2 > conn1.
            session
                .enqueue_event(&ticket_epoch2, "Add", &[AgeM6Arg::Int(2)])
                .unwrap();
            let conn2_tickets = session.reconnect().expect("disconnect and reconnect");
            let conn2 = session.connection_gen();
            assert!(conn2 > conn1);

            // Old hold from conn1 rejected locally with CrossConnectionHandle.
            let hold_err = session.read_hold(&hold_conn1).unwrap_err();
            assert_eq!(hold_err.code, "session.cross-connection");
            drop(hold_conn1);

            // Queued event from conn1 rejected in-flight; old permit from conn1 rejected.
            let err = session.dispatch_next(&registry, &permit_conn1).unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::InFlight);
            assert_eq!(err.code, "age.m6.in-flight-stale-generation");

            let ticket_conn2 = &conn2_tickets["panel-a"];
            let err = session
                .dispatch_event(
                    &registry,
                    &permit_conn1,
                    ticket_conn2,
                    "Add",
                    &[AgeM6Arg::Int(9)],
                )
                .unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::InFlight);
            assert_eq!(err.code, "authority.connection-invalidated");
            assert_eq!(session.observe_i32("panel-a").unwrap(), vec![0, 0, 0]);

            // Fresh permit on conn2 succeeds on reused `"panel-a"`.
            let permit_conn2 = host_mint_permit(&registry, &session, "panel-a");
            let r_conn2 = session
                .dispatch_event(
                    &registry,
                    &permit_conn2,
                    ticket_conn2,
                    "Add",
                    &[AgeM6Arg::Int(9)],
                )
                .unwrap();
            assert_eq!(r_conn2.globals_i32, vec![9, 0, 9]);

            // Acquire external ResultHold + clone (2 local owners -> last release fires once).
            let ext_hold_1 = session.hold_published_result().expect("hold on conn2");
            let ext_hold_2 = ext_hold_1.clone();
            assert_eq!(ext_hold_1.local_owner_count(), 2);

            // Enqueue one pending event, then close -> stops accepting, reaps instances,
            // releases internal hold, closes session, rejects late arrivals.
            session
                .enqueue_event(ticket_conn2, "Add", &[AgeM6Arg::Int(1)])
                .unwrap();
            let close_summary = session.close().expect("close session");
            assert!(close_summary.released_internal_hold);
            assert!(close_summary.closed_remote_session);
            assert_eq!(close_summary.live_instances_after_close, 0);
            assert_eq!(close_summary.active_call_leases_after_close, 0);
            assert_eq!(close_summary.pending_queue_cleared, 1);

            // Late arrivals after close MUST fail with 0 executions/commits.
            let late_enq = session
                .enqueue_event(ticket_conn2, "Add", &[AgeM6Arg::Int(1)])
                .unwrap_err();
            assert_eq!(late_enq.stage, AgeM6RejectStage::PreEnqueue);
            assert_eq!(late_enq.code, "age.m6.session-closed");
            let late_disp = session.dispatch_next(&registry, &permit_conn2).unwrap_err();
            assert_eq!(late_disp.stage, AgeM6RejectStage::InFlight);
            assert_eq!(late_disp.code, "age.m6.session-closed");
            let late_upd = session.update_module("main", &env.panel_g1).unwrap_err();
            assert_eq!(late_upd.stage, AgeM6RejectStage::Lifecycle);
            assert_eq!(late_upd.code, "age.m6.session-closed");

            // External ResultHold survives close until LAST local owner releases once!
            let held = session
                .read_hold(&ext_hold_1)
                .expect("external hold readable after close");
            assert_eq!(held.terminal, ServiceTerminalKind::Success);
            let first_rel = ext_hold_2.release().expect("first local release");
            assert_eq!(
                first_rel,
                ReleaseOutcome::LocalOwnerReleased {
                    remaining_local_owners: 1
                }
            );
            let before_last = session.m5ps_stats().unwrap();
            assert_eq!(before_last.sessions, 0);
            assert_eq!(before_last.holds, 1);

            let last_rel = ext_hold_1.release().expect("final remote release");
            assert!(matches!(last_rel, ReleaseOutcome::RemoteReleased { .. }));

            // Final resource check: calls, instances, sessions, results, holds, refs ALL == 0!
            let final_stats = session.m5ps_stats().unwrap();
            assert!(
                final_stats.is_zero_resources(),
                "expected zero M5PS resources, got {final_stats:?}"
            );
            let m = session.metrics();
            assert_eq!(m.live_instances, 0);
            assert_eq!(m.active_call_leases, 0);
            assert_eq!(m.active_views, 0);
            assert_eq!(m.live_owned_bytes, 0);
            assert_eq!(m.inprocess_dispatches, 3);

            let rep = session.shutdown().unwrap();
            assert_eq!(rep.exit_code, Some(0));
            assert!(rep.reaped_process_tree);
            assert_eq!(rep.confirmed_remote_closes, 1);
            assert_eq!(rep.confirmed_remote_releases, 2);
        },
    );
}

// ---------------------------------------------------------------------------
// V-04 / AC-04: Default RACE path untouched, strict config/cross-package gate
// ---------------------------------------------------------------------------

#[test]
fn ui295_v04_config_boundary_and_default_race_untouched() {
    let started = Instant::now();
    let Some(env) = load_env("v04-compat") else {
        return;
    };
    timed(
        "ui295_v04_config_boundary_and_default_race_untouched",
        started,
        || {
            // 1. Default RACE path works without any M5PS/M4CE tools and keeps its backend name.
            let race = AgeSession::open(&env.counter, 1).expect("default RACE open");
            assert_eq!(race.event_backend(), "race/ace-av");
            assert_eq!(race.checked_events(), None);

            // 2. Reject ordinary `rules-v1` config (cannot substitute non-AGE profile).
            let err = M6AgeProducerConfig::new(
                &env.m5ps_tool,
                &env.m5ps_component_frontend,
                CONFIG_ORDINARY,
                &env.m4ce_tool,
                &env.m4ce_gen1,
                &env.m4ce_identity,
                env.scratch.join("bad-cfg"),
            )
            .unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::Preparation);
            assert_eq!(err.code, "age.m6.config-unsupported");

            // 3. Reject cross-package/cross-profile substitution (component frontend loaded as package).
            let err = M6AgeProducerConfig::new(
                &env.m5ps_tool,
                &env.m5ps_component_frontend,
                CONFIG_PACKAGE,
                &env.m4ce_tool,
                &env.m4ce_gen1,
                &env.m4ce_identity,
                env.scratch.join("cross-cfg"),
            )
            .unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::Preparation);
            assert_eq!(err.code, "PREPARATION STALE");

            // 4. Reject missing tool and non-absolute Gen1 dir without spawning or falling back.
            let err = M6AgeProducerConfig::new(
                env.scratch.join("missing-m5ps"),
                &env.m5ps_component_frontend,
                CONFIG_COMPONENT,
                &env.m4ce_tool,
                &env.m4ce_gen1,
                &env.m4ce_identity,
                env.scratch.join("missing-tool"),
            )
            .unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::Preparation);
            assert_eq!(err.code, "PREPARATION MISSING");

            let err = M6AgeProducerConfig::new(
                &env.m5ps_tool,
                &env.m5ps_component_frontend,
                CONFIG_COMPONENT,
                &env.m4ce_tool,
                PathBuf::from("relative/gen1"),
                &env.m4ce_identity,
                env.scratch.join("rel-gen1"),
            )
            .unwrap_err();
            assert_eq!(err.stage, AgeM6RejectStage::Preparation);
            assert_eq!(err.code, "PREPARATION CORRUPT");

            // 5. If `M5PS_PACKAGE_FRONTEND` (`rules-age-package-v1`) is also prepared,
            //    verify Panel opens and executes cleanly under `rules-age-package-v1` too!
            if let Some(pkg_dir) = &env.m5ps_package_frontend {
                let pkg_cfg = M6AgeProducerConfig::new(
                    &env.m5ps_tool,
                    pkg_dir,
                    CONFIG_PACKAGE,
                    &env.m4ce_tool,
                    &env.m4ce_gen1,
                    &env.m4ce_identity,
                    env.scratch.join("pkg-session"),
                )
                .expect("verified M6 package config");
                let mut session =
                    AgeSession::open_m6(pkg_cfg, "ui295-pkg", "Panel", &env.panel_g1, &["panel-a"])
                        .expect("open_m6 Panel under rules-age-package-v1");
                let registry = HostAuthorityRegistry::new();
                let permit = host_mint_permit(&registry, &session, "panel-a");
                let ticket = session.dispatch_ticket("panel-a").unwrap();
                let rec = session
                    .dispatch_event(&registry, &permit, &ticket, "Add", &[AgeM6Arg::Int(7)])
                    .unwrap();
                assert_eq!(rec.globals_i32, vec![7, 0, 7]);
                assert_eq!(rec.abc_blake3, session.published_abc_blake3());
                session.close().unwrap();
                assert!(session.m5ps_stats().unwrap().is_zero_resources());
                let rep = session.shutdown().unwrap();
                assert_eq!(rep.exit_code, Some(0));
            }
        },
    );
}
