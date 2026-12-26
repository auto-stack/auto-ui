//! PLAN-296 (M6 B6): Session-bound component checked-event generation,
//! isolated candidate staging, PLAN-1478 verification execution permits,
//! and atomic publication with last-good preservation.
//!
//! Responsibilities:
//! - Explicit opt-in only (`M6_AACE_UI=1`); default RACE generation never
//!   constructs this host and never spawns session/event tools.
//! - Uses PLAN-1475 `ServiceSessionClient` (`M5PS/1`, `rules-age-component-v1`)
//!   and PLAN-1450 `M4CheckedEvents` (`M4CE/1`) with the exact same file
//!   inventory, versions, open epochs, and author bytes.
//! - Validates component, implementation, connection, session, request,
//!   config, frontend, M4CE identity, package, entry, module generation,
//!   file inventory, and result generation BEFORE consulting any cache, and
//!   re-verifies current identity even on cache hits.
//! - Keeps `auto-ui-compiler` free of tool-spawning: hands pre-verified
//!   `CheckedReport` facts to `RustGenerator::enable_checked_events`.
//! - Stages generated Rust and compiled headless candidate binaries in an
//!   isolated per-attempt staging directory (never overwriting published output
//!   in place), computes per-file SHA-256 and `candidate_artifact_digest`, and
//!   gates execution + publication on PLAN-1478 `HostAuthorityRegistry`
//!   (`PermitOperation::ComponentVerifyProduct` bound to
//!   `candidate_artifact_digest`).
//! - Preserves previous published good artifacts byte-for-byte on check
//!   diagnostics, refusal, generation error, compile error, run failure,
//!   revocation, disconnect, cancellation, or late arrival, and cleans up all
//!   owned staging directories and holds to zero.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use auto_host_runtime::ace_impl::AceImplChoice;
use auto_host_runtime::service_authority::{
    AuthorityError, HostAuthorityRegistry, PermitGrantRequest, PermitOperation,
    PermitVerificationReceipt, PermitVerifyTarget, ServiceExecPermit,
};
use auto_host_runtime::service_diagnostic::{ServiceDiagnosticEnvelope, ServiceTerminalKind};
use auto_host_runtime::service_session::{
    CheckOutcome, ConnectionIdentity, ConnectionInvalidation, PendingCheck, PreparedM5psFrontend,
    PublishableCheck, PublishedDiag, ReleaseOutcome, RequestBinding, ResultHold, ResultRef,
    ServiceSessionClient, ServiceSessionConfig, ServiceSessionError, SessionDropReport,
    SessionHandle, SessionIdentity, SessionProjectSnapshot, SessionSourceFile, SessionStats,
    CONFIG_COMPONENT,
};
use auto_ui_compiler::aura::extract::extract_widget_from_decl;
use auto_ui_compiler::parse_ui;
use auto_ui_compiler::ui_gen::checked_events::{
    CheckedEventError, CheckedEventSource, CheckedReport, ExpectedRequest,
};
use auto_ui_compiler::ui_gen::rust::{CheckedEventInput, CheckedSendReceipt, RustGenerator};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::m4_checked_events::{
    M4CheckedEvents, ENV_GEN1 as ENV_M4CE_GEN1, ENV_IDENTITY as ENV_M4CE_IDENTITY,
    ENV_TOOL as ENV_M4CE_TOOL,
};

pub const ENV_OPT_IN: &str = "M6_AACE_UI";
pub const ENV_M5PS_TOOL: &str = "M5PS_TOOL";
pub const ENV_M5PS_COMPONENT_FRONTEND: &str = "M5PS_COMPONENT_FRONTEND";
pub const ENV_M4_EVENTS_HARNESS: &str = "M4_EVENTS_HARNESS";
pub const ARTIFACT_MANIFEST_SCHEMA: &str = "auto-ui.m6-component-artifact/1";

static NEXT_STAGING_SEQ: AtomicU64 = AtomicU64::new(1);

// ---------------------------------------------------------------------------
// Configuration & fail-closed environment loader
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct M6ComponentEnv {
    pub m5ps_tool: PathBuf,
    pub m5ps_frontend: PreparedM5psFrontend,
    pub m4ce_tool: PathBuf,
    pub m4ce_gen1: PathBuf,
    pub m4ce_identity_path: PathBuf,
    pub m4ce_identity: (String, String, String),
    pub harness_dir: PathBuf,
}

impl M6ComponentEnv {
    /// Load and fail-closed verify every prepared tool, frontend, identity,
    /// and headless runtime harness required for PLAN-296 M6 component
    /// sessions.
    pub fn from_env() -> Result<Self, String> {
        let req_abs = |name: &str| -> Result<PathBuf, String> {
            let val = std::env::var(name).map_err(|_| format!("`{name}` is not set"))?;
            let path = PathBuf::from(val);
            if !path.is_absolute() {
                return Err(format!("`{name}` must be an absolute path"));
            }
            Ok(path)
        };
        let m5ps_tool = req_abs(ENV_M5PS_TOOL)?;
        let m5ps_frontend_dir = req_abs(ENV_M5PS_COMPONENT_FRONTEND)?;
        let m4ce_tool = req_abs(ENV_M4CE_TOOL)?;
        let m4ce_gen1 = req_abs(ENV_M4CE_GEN1)?;
        let m4ce_identity_path = req_abs(ENV_M4CE_IDENTITY)?;
        let harness_dir = req_abs(ENV_M4_EVENTS_HARNESS)?;

        if !m5ps_tool.is_file() {
            return Err(format!(
                "M5PS tool `{}` is missing or not a file",
                m5ps_tool.display()
            ));
        }
        let m5ps_frontend = PreparedM5psFrontend::load(&m5ps_frontend_dir, CONFIG_COMPONENT)
            .map_err(|e| format!("M5PS component frontend invalid: {e}"))?;

        let probe_state = std::env::temp_dir().join("auto-ui-m6-env-probe");
        let m4ce = M4CheckedEvents::new(&m4ce_tool, &m4ce_gen1, &m4ce_identity_path, &probe_state)?;
        let m4ce_identity = m4ce.identity().clone();

        let rlib = harness_dir.join("libauto_ui_runtime.rlib");
        if !rlib.is_file() {
            return Err(format!(
                "headless harness `{}` is missing; run scripts/m4_prepare_event_harness.sh",
                rlib.display()
            ));
        }
        Ok(Self {
            m5ps_tool,
            m5ps_frontend,
            m4ce_tool,
            m4ce_gen1,
            m4ce_identity_path,
            m4ce_identity,
            harness_dir,
        })
    }
}

// ---------------------------------------------------------------------------
// Error taxonomy
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComponentSessionError {
    Configuration(String),
    Session(ServiceSessionError),
    ProjectCheckRefused {
        code: String,
        rc: i64,
        terminal: ServiceTerminalKind,
        message: String,
    },
    Identity {
        code: &'static str,
        message: String,
    },
    CheckedEvents(CheckedEventError),
    Generation {
        code: String,
        message: String,
    },
    Compile {
        exit_code: i32,
        stderr: String,
    },
    Authority(AuthorityError),
    RunFailed {
        exit_code: i32,
        stdout: String,
        stderr: String,
    },
    CancelledOrStale {
        code: &'static str,
        message: String,
    },
    Io(String),
}

impl ComponentSessionError {
    pub fn code(&self) -> &str {
        match self {
            Self::Configuration(_) => "m6.config",
            Self::Session(e) => e.code(),
            Self::ProjectCheckRefused { code, .. } => code.as_str(),
            Self::Identity { code, .. } => code,
            Self::CheckedEvents(e) => e.code.as_str(),
            Self::Generation { code, .. } => code.as_str(),
            Self::Compile { .. } => "m6.compile-failed",
            Self::Authority(e) => e.code(),
            Self::RunFailed { .. } => "m6.run-failed",
            Self::CancelledOrStale { code, .. } => code,
            Self::Io(_) => "m6.io",
        }
    }
}

impl fmt::Display for ComponentSessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(m) => write!(f, "m6.config: {m}"),
            Self::Session(e) => write!(f, "m6.session: {e}"),
            Self::ProjectCheckRefused {
                code,
                rc,
                terminal,
                message,
            } => write!(
                f,
                "m6.project-check-refused [{code} rc={rc} {terminal:?}]: {message}"
            ),
            Self::Identity { code, message } => write!(f, "{code}: {message}"),
            Self::CheckedEvents(e) => write!(f, "{}", e.render()),
            Self::Generation { code, message } => write!(f, "{code}: {message}"),
            Self::Compile { exit_code, stderr } => {
                write!(f, "m6.compile-failed (exit={exit_code}): {stderr}")
            }
            Self::Authority(e) => write!(f, "{e}"),
            Self::RunFailed {
                exit_code,
                stdout,
                stderr,
            } => write!(
                f,
                "m6.run-failed (exit={exit_code}): stdout=`{stdout}` stderr=`{stderr}`"
            ),
            Self::CancelledOrStale { code, message } => write!(f, "{code}: {message}"),
            Self::Io(m) => write!(f, "m6.io: {m}"),
        }
    }
}

impl std::error::Error for ComponentSessionError {}

impl From<ServiceSessionError> for ComponentSessionError {
    fn from(value: ServiceSessionError) -> Self {
        Self::Session(value)
    }
}

impl From<AuthorityError> for ComponentSessionError {
    fn from(value: AuthorityError) -> Self {
        Self::Authority(value)
    }
}

impl From<CheckedEventError> for ComponentSessionError {
    fn from(value: CheckedEventError) -> Self {
        Self::CheckedEvents(value)
    }
}

// ---------------------------------------------------------------------------
// Published artifact manifest, SHA-256 snapshots, and reopen/re-run
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishedFileDigest {
    pub bytes: usize,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishedManifest {
    pub schema: String,
    pub component: String,
    pub instance_id: String,
    pub package: String,
    pub entry: String,
    pub request_id: String,
    pub module_generation: i64,
    pub result_gen: u64,
    pub connection_gen: u64,
    pub session_id: String,
    pub open_gen: u64,
    pub source_snapshot_hash: String,
    pub candidate_artifact_digest: String,
    pub files: BTreeMap<String, PublishedFileDigest>,
}

/// Complete digest snapshot of a published directory (manifest + every listed
/// file) for byte-for-byte preservation verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedSnapshotDigest {
    pub manifest_sha256: String,
    pub manifest: PublishedManifest,
    pub file_sha256s: BTreeMap<String, String>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Deterministic BLAKE3 digest binding all files in a candidate artifact.
pub fn compute_candidate_artifact_digest(files: &BTreeMap<String, PublishedFileDigest>) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"auto-ui.m6-candidate-artifact/1\n");
    for (name, digest) in files {
        hasher.update(name.as_bytes());
        hasher.update(&[0]);
        hasher.update(digest.bytes.to_string().as_bytes());
        hasher.update(&[0]);
        hasher.update(digest.sha256.as_bytes());
        hasher.update(&[0]);
    }
    hasher.finalize().to_hex().to_string()
}

/// Deterministic BLAKE3 hash over the exact project snapshot shared between
/// `M5PS/1` and `M4CE/1`.
pub fn compute_project_snapshot_hash(
    package: &str,
    entry: &str,
    config: &str,
    frontend_identity: &str,
    module_generation: i64,
    files: &[SessionSourceFile],
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"auto-ui.m6-project-snapshot/1\n");
    hasher.update(package.as_bytes());
    hasher.update(&[0]);
    hasher.update(entry.as_bytes());
    hasher.update(&[0]);
    hasher.update(config.as_bytes());
    hasher.update(&[0]);
    hasher.update(frontend_identity.as_bytes());
    hasher.update(&[0]);
    hasher.update(module_generation.to_string().as_bytes());
    hasher.update(&[0]);
    for f in files {
        hasher.update(f.name.as_bytes());
        hasher.update(&[0]);
        hasher.update(f.version.to_string().as_bytes());
        hasher.update(&[0]);
        hasher.update(f.epoch.to_string().as_bytes());
        hasher.update(&[0]);
        hasher.update(&f.bytes);
        hasher.update(&[0]);
    }
    hasher.finalize().to_hex().to_string()
}

/// Read a published directory's manifest and recompute SHA-256 for every file
/// on disk, proving integrity and allowing byte-for-byte before/after diffs.
pub fn snapshot_published_dir(
    dir: &Path,
) -> Result<PublishedSnapshotDigest, ComponentSessionError> {
    let manifest_path = dir.join("manifest.json");
    let manifest_bytes = std::fs::read(&manifest_path).map_err(|e| {
        ComponentSessionError::Io(format!("read `{}`: {e}", manifest_path.display()))
    })?;
    let manifest: PublishedManifest = serde_json::from_slice(&manifest_bytes).map_err(|e| {
        ComponentSessionError::Io(format!("parse `{}`: {e}", manifest_path.display()))
    })?;
    if manifest.schema != ARTIFACT_MANIFEST_SCHEMA {
        return Err(ComponentSessionError::Identity {
            code: "m6.artifact-schema",
            message: format!("unexpected manifest schema `{}`", manifest.schema),
        });
    }
    let mut file_sha256s = BTreeMap::new();
    let mut recomputed = BTreeMap::new();
    for (name, declared) in &manifest.files {
        let p = dir.join(name);
        let bytes = std::fs::read(&p)
            .map_err(|e| ComponentSessionError::Io(format!("read `{}`: {e}", p.display())))?;
        let digest = sha256_hex(&bytes);
        if bytes.len() != declared.bytes || digest != declared.sha256 {
            return Err(ComponentSessionError::Identity {
                code: "m6.artifact-corrupt",
                message: format!(
                    "published file `{name}` changed on disk (expected {}, got {digest})",
                    declared.sha256
                ),
            });
        }
        file_sha256s.insert(name.clone(), digest.clone());
        recomputed.insert(
            name.clone(),
            PublishedFileDigest {
                bytes: bytes.len(),
                sha256: digest,
            },
        );
    }
    let recomputed_candidate = compute_candidate_artifact_digest(&recomputed);
    if recomputed_candidate != manifest.candidate_artifact_digest {
        return Err(ComponentSessionError::Identity {
            code: "m6.artifact-corrupt",
            message: format!(
                "candidate_artifact_digest mismatch: manifest={} recomputed={recomputed_candidate}",
                manifest.candidate_artifact_digest
            ),
        });
    }
    Ok(PublishedSnapshotDigest {
        manifest_sha256: sha256_hex(&manifest_bytes),
        manifest,
        file_sha256s,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentRunOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub elapsed: Duration,
}

/// Verified published artifact that can be independently reopened after a
/// failed generation or host restart and re-executed while its original
/// PLAN-1478 execution permit remains valid.
#[derive(Debug, Clone)]
pub struct PublishedArtifact {
    pub dir: PathBuf,
    pub manifest: PublishedManifest,
    pub manifest_sha256: String,
}

impl PublishedArtifact {
    /// Reopen a previously published good artifact directory from disk,
    /// verifying manifest schema, per-file SHA-256, and candidate digest.
    pub fn reopen(dir: &Path) -> Result<Self, ComponentSessionError> {
        let snap = snapshot_published_dir(dir)?;
        Ok(Self {
            dir: dir.to_path_buf(),
            manifest: snap.manifest,
            manifest_sha256: snap.manifest_sha256,
        })
    }

    pub fn candidate_artifact_digest(&self) -> &str {
        &self.manifest.candidate_artifact_digest
    }

    pub fn executable_path(&self) -> PathBuf {
        self.dir.join("component")
    }

    /// Re-run the published good artifact under an active PLAN-1478
    /// `ComponentVerifyProduct` permit bound to this exact artifact manifest.
    pub fn run_authorized(
        &self,
        authority: &HostAuthorityRegistry,
        permit: &ServiceExecPermit,
        target: &PermitVerifyTarget,
    ) -> Result<(ComponentRunOutput, PermitVerificationReceipt), ComponentSessionError> {
        // Re-verify full manifest and files on disk before authorizing execution
        // so tampered or superseded artifacts can never run under an old permit.
        let fresh = snapshot_published_dir(&self.dir)?;
        if fresh.manifest != self.manifest {
            return Err(ComponentSessionError::Identity {
                code: "m6.artifact-changed",
                message: "published artifact manifest changed since reopen".into(),
            });
        }
        validate_target_against_manifest(target, &self.manifest, None, None)?;
        let receipt = authority.consume(permit, target)?;
        let out = run_compiled_binary(&self.executable_path())?;
        if out.exit_code != 0 {
            return Err(ComponentSessionError::RunFailed {
                exit_code: out.exit_code,
                stdout: out.stdout,
                stderr: out.stderr,
            });
        }
        Ok((out, receipt))
    }
}

fn validate_target_against_manifest(
    target: &PermitVerifyTarget,
    manifest: &PublishedManifest,
    expected_impl: Option<AceImplChoice>,
    expected_holder: Option<&str>,
) -> Result<(), ComponentSessionError> {
    if target.operation != PermitOperation::ComponentVerifyProduct {
        return Err(ComponentSessionError::Authority(
            AuthorityError::OperationMismatch {
                expected: PermitOperation::ComponentVerifyProduct,
                actual: target.operation,
            },
        ));
    }
    let want_holder =
        expected_holder.or_else(|| manifest.session_id.rsplit_once(':').map(|(owner, _)| owner));
    if let Some(holder) = want_holder {
        if target.holder != holder {
            return Err(ComponentSessionError::Authority(
                AuthorityError::HolderMismatch {
                    expected: holder.to_string(),
                    actual: target.holder.clone(),
                },
            ));
        }
    }
    if let Some(impl_choice) = expected_impl {
        if target.impl_choice != impl_choice {
            return Err(ComponentSessionError::Authority(
                AuthorityError::ImplMismatch {
                    expected: impl_choice,
                    actual: target.impl_choice,
                },
            ));
        }
    }
    if target.connection_gen != manifest.connection_gen {
        return Err(ComponentSessionError::Authority(
            AuthorityError::ConnectionGenMismatch {
                expected: manifest.connection_gen,
                actual: target.connection_gen,
            },
        ));
    }
    if target.session_id != manifest.session_id || target.open_gen != manifest.open_gen {
        return Err(ComponentSessionError::Authority(
            AuthorityError::SessionMismatch {
                expected_session: manifest.session_id.clone(),
                actual_session: target.session_id.clone(),
                expected_open_gen: manifest.open_gen,
                actual_open_gen: target.open_gen,
            },
        ));
    }
    if target.instance_id != manifest.instance_id {
        return Err(ComponentSessionError::Authority(
            AuthorityError::InstanceMismatch {
                expected: manifest.instance_id.clone(),
                actual: target.instance_id.clone(),
            },
        ));
    }
    if target.source_snapshot_hash != manifest.source_snapshot_hash {
        return Err(ComponentSessionError::Authority(
            AuthorityError::SnapshotMismatch {
                expected: manifest.source_snapshot_hash.clone(),
                actual: target.source_snapshot_hash.clone(),
            },
        ));
    }
    if target.published_result_gen != manifest.result_gen {
        return Err(ComponentSessionError::Authority(
            AuthorityError::PublishedGenMismatch {
                expected: manifest.result_gen,
                actual: target.published_result_gen,
            },
        ));
    }
    if target.candidate_artifact_digest.as_deref()
        != Some(manifest.candidate_artifact_digest.as_str())
    {
        return Err(ComponentSessionError::Authority(
            AuthorityError::CandidateArtifactMismatch {
                expected: Some(manifest.candidate_artifact_digest.clone()),
                actual: target.candidate_artifact_digest.clone(),
            },
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Request, injected failures, staged candidate, and cache key
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InjectedFailure {
    /// Fail during pure generation before staging or publishing.
    Generation,
    /// Inject a Rust compilation error into the staged candidate.
    Compile,
    /// Inject a runtime assertion failure into the staged driver.
    Run,
}

#[derive(Debug, Clone)]
pub struct ComponentGenRequest {
    pub request_id: String,
    pub package: String,
    pub entry: String,
    pub component: String,
    pub instance_id: String,
    pub module_generation: i64,
    pub open_gen: u64,
    pub files: Vec<SessionSourceFile>,
    /// Rust statements executed inside headless `main()` after `app.render()`.
    pub driver_steps: String,
    pub eval_probe: bool,
    /// Optional explicit overrides for V-03 negative controls.
    pub expected_config_override: Option<String>,
    pub expected_frontend_override: Option<String>,
    pub expected_m4ce_identity_override: Option<(String, String, String)>,
    pub expected_request_id_override: Option<String>,
    pub inject_failure: Option<InjectedFailure>,
    /// Optional pre-constructed report for testing compiler-side span rejections
    /// (e.g. cross-file span / overlapping span) without altering `M4CE/1`.
    pub override_checked_report: Option<CheckedReport>,
}

impl ComponentGenRequest {
    pub fn to_m5ps_snapshot(&self) -> SessionProjectSnapshot {
        SessionProjectSnapshot::new(
            self.request_id.clone(),
            self.package.clone(),
            self.entry.clone(),
            self.expected_config_override
                .clone()
                .unwrap_or_else(|| CONFIG_COMPONENT.to_string()),
            self.files.clone(),
        )
    }

    pub fn entry_source(&self) -> Result<&str, ComponentSessionError> {
        self.files
            .iter()
            .find(|f| f.name == self.entry)
            .and_then(|f| f.text())
            .ok_or_else(|| ComponentSessionError::Identity {
                code: "m6.missing-entry",
                message: format!("entry file `{}` missing or non-UTF-8", self.entry),
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ComponentCacheKey {
    component: String,
    impl_choice: String,
    connection_gen: u64,
    session_token: i64,
    session_owner: String,
    config: String,
    frontend_identity: String,
    m4ce_identity: (String, String, String),
    package: String,
    entry: String,
    module_generation: i64,
    result_gen: u64,
    files: Vec<(String, i64, i64, usize, String)>,
}

/// Isolated staged candidate waiting for PLAN-1478 verification execution
/// authorization before any execution or atomic publication can occur.
///
/// Dropping a `StagedCandidate` without publishing automatically removes its
/// isolated staging directory from disk and releases its read-only hold.
pub struct StagedCandidate {
    staging_dir: PathBuf,
    owned_staging_dirs: Arc<Mutex<BTreeSet<PathBuf>>>,
    promoted: bool,
    result_hold: Option<ResultHold>,
    request_binding: RequestBinding,
    pub manifest: PublishedManifest,
    pub generated_rust: String,
    pub receipts: Vec<CheckedSendReceipt>,
    pub compile_elapsed: Duration,
    pub m4ce_snapshot: String,
    pub cache_hit: bool,
}

impl StagedCandidate {
    pub fn staging_dir(&self) -> &Path {
        &self.staging_dir
    }

    pub fn candidate_artifact_digest(&self) -> &str {
        &self.manifest.candidate_artifact_digest
    }

    pub fn source_snapshot_hash(&self) -> &str {
        &self.manifest.source_snapshot_hash
    }

    pub fn result_gen(&self) -> u64 {
        self.manifest.result_gen
    }

    pub fn module_generation(&self) -> i64 {
        self.manifest.module_generation
    }

    pub fn request_binding(&self) -> &RequestBinding {
        &self.request_binding
    }

    /// Borrow the read-only `M5PS/1` hold protecting this candidate's source
    /// check result. A `ResultHold` NEVER grants execution authority.
    pub fn result_hold(&self) -> Option<&ResultHold> {
        self.result_hold.as_ref()
    }

    /// Build a PLAN-1478 `PermitGrantRequest` for `ComponentVerifyProduct`
    /// explicitly bound to this candidate's `candidate_artifact_digest` and
    /// live session invalidation signal.
    pub fn permit_grant_request(&self, session: &SessionIdentity) -> PermitGrantRequest {
        PermitGrantRequest::for_session(
            session,
            PermitOperation::ComponentVerifyProduct,
            self.manifest.open_gen,
            self.manifest.instance_id.clone(),
            self.manifest.source_snapshot_hash.clone(),
            self.manifest.result_gen,
        )
        .with_candidate_artifact_digest(self.manifest.candidate_artifact_digest.clone())
    }

    /// Build the matching `PermitVerifyTarget` for this staged candidate.
    pub fn verify_target(&self, session: &SessionIdentity) -> PermitVerifyTarget {
        PermitVerifyTarget::from_scope(&self.permit_grant_request(session).scope)
    }

    /// Explicitly release the read-only `ResultHold` and delete the isolated
    /// staging directory without executing or publishing.
    pub fn discard(mut self) -> Result<Option<ReleaseOutcome>, ComponentSessionError> {
        let outcome = if let Some(hold) = self.result_hold.take() {
            Some(hold.release()?)
        } else {
            None
        };
        self.cleanup_staging_dir();
        Ok(outcome)
    }

    fn cleanup_staging_dir(&mut self) {
        if !self.promoted {
            let _ = std::fs::remove_dir_all(&self.staging_dir);
            if let Ok(mut guard) = self.owned_staging_dirs.lock() {
                guard.remove(&self.staging_dir);
            }
            self.promoted = true;
        }
    }
}

impl Drop for StagedCandidate {
    fn drop(&mut self) {
        self.cleanup_staging_dir();
    }
}

#[derive(Debug)]
pub enum ProjectCheckStep {
    /// Clean `M5PS/1` check (`PUBLISH`, 0 diagnostics) with an active read-only
    /// `ResultHold`. Does NOT grant execution authority.
    Clean {
        published: PublishableCheck,
        hold: ResultHold,
    },
    /// Publishable source diagnostics from `M5PS/1` (e.g. swapped `SelectDay`
    /// arguments). Diagnostics may be published; failed checks NEVER become
    /// executable candidates and NEVER overwrite published artifacts.
    DiagnosticsOnly {
        published: PublishableCheck,
        per_file_diags: BTreeMap<String, Vec<PublishedDiag>>,
        result_ref: ResultRef,
        envelope: ServiceDiagnosticEnvelope,
    },
}

pub enum PrepareOutcome {
    Candidate(StagedCandidate),
    DiagnosticsOnly {
        published: PublishableCheck,
        per_file_diags: BTreeMap<String, Vec<PublishedDiag>>,
        result_ref: ResultRef,
        envelope: ServiceDiagnosticEnvelope,
    },
}

#[derive(Debug, Clone)]
pub struct PublishedVerification {
    pub artifact: PublishedArtifact,
    pub run_output: ComponentRunOutput,
    pub consume_receipt: PermitVerificationReceipt,
    pub publish_receipt: PermitVerificationReceipt,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostMetrics {
    pub m5ps_checks: u64,
    pub m4ce_calls: u64,
    pub cache_hits: u64,
    pub generations_succeeded: u64,
    pub verifications_executed: u64,
    pub atomic_publications: u64,
    pub preserved_on_failure: u64,
}

// ---------------------------------------------------------------------------
// Pre-verified in-memory CheckedEventSource (keeps auto-ui-compiler tool-free)
// ---------------------------------------------------------------------------

struct PreVerifiedEventSource {
    expected_component: String,
    expected_generation: i64,
    expected_identity: (String, String, String),
    expected_source_len: usize,
    report: CheckedReport,
}

impl CheckedEventSource for PreVerifiedEventSource {
    fn check(
        &self,
        component: &str,
        source: &str,
        expected: &ExpectedRequest,
    ) -> Result<CheckedReport, CheckedEventError> {
        if component != self.expected_component || expected.component != self.expected_component {
            return Err(CheckedEventError {
                code: "m4.event/identity".into(),
                stage: "identity".into(),
                message: format!(
                    "component mismatch: expected `{}`, got `{component}`",
                    self.expected_component
                ),
                range: None,
            });
        }
        if expected.module_generation != self.expected_generation {
            return Err(CheckedEventError {
                code: "m4.event/generation".into(),
                stage: "identity".into(),
                message: format!(
                    "generation mismatch: expected {}, got {}",
                    self.expected_generation, expected.module_generation
                ),
                range: None,
            });
        }
        if expected.identity != self.expected_identity {
            return Err(CheckedEventError {
                code: "m4.event/identity".into(),
                stage: "identity".into(),
                message: "identity mismatch inside pre-verified compiler handoff".into(),
                range: None,
            });
        }
        if source.len() != self.expected_source_len {
            return Err(CheckedEventError {
                code: "m4.event/source-identity".into(),
                stage: "identity".into(),
                message: "source length changed during compiler handoff".into(),
                range: None,
            });
        }
        Ok(self.report.clone())
    }
}

// ---------------------------------------------------------------------------
// Main PLAN-296 Component Session Host
// ---------------------------------------------------------------------------

pub struct M6ComponentHost {
    session_client: ServiceSessionClient,
    m4ce: M4CheckedEvents,
    authority: Arc<HostAuthorityRegistry>,
    harness_dir: PathBuf,
    staging_root: PathBuf,
    published_dir: PathBuf,
    owned_staging_dirs: Arc<Mutex<BTreeSet<PathBuf>>>,
    checked_cache: HashMap<ComponentCacheKey, (CheckedReport, String)>,
    published_diagnostics: BTreeMap<String, Vec<PublishedDiag>>,
    published_artifact: Option<PublishedArtifact>,
    latest_published_generation: i64,
    latest_published_result_gen: u64,
    cancelled_requests: BTreeSet<String>,
    closed_sessions: BTreeSet<String>,
    metrics: HostMetrics,
}

impl M6ComponentHost {
    pub fn spawn(
        env: &M6ComponentEnv,
        authority: Arc<HostAuthorityRegistry>,
        work_root: &Path,
    ) -> Result<Self, ComponentSessionError> {
        let snap_root = work_root.join("m5ps-snaps");
        let m4ce_state = work_root.join("m4ce-state");
        let staging_root = work_root.join("staging");
        let published_dir = work_root.join("published");
        std::fs::create_dir_all(&staging_root).map_err(|e| {
            ComponentSessionError::Io(format!(
                "create staging root `{}`: {e}",
                staging_root.display()
            ))
        })?;
        let sess_cfg =
            ServiceSessionConfig::new(&env.m5ps_tool, env.m5ps_frontend.clone(), &snap_root)?
                .with_impl_choice(AceImplChoice::Auto)
                .with_wire_impl_id("aace");
        let session_client = ServiceSessionClient::spawn(sess_cfg)?;
        let m4ce = M4CheckedEvents::new(
            &env.m4ce_tool,
            &env.m4ce_gen1,
            &env.m4ce_identity_path,
            &m4ce_state,
        )
        .map_err(ComponentSessionError::Configuration)?;
        Ok(Self {
            session_client,
            m4ce,
            authority,
            harness_dir: env.harness_dir.clone(),
            staging_root,
            published_dir,
            owned_staging_dirs: Arc::new(Mutex::new(BTreeSet::new())),
            checked_cache: HashMap::new(),
            published_diagnostics: BTreeMap::new(),
            published_artifact: None,
            latest_published_generation: 0,
            latest_published_result_gen: 0,
            cancelled_requests: BTreeSet::new(),
            closed_sessions: BTreeSet::new(),
            metrics: HostMetrics::default(),
        })
    }

    pub fn authority(&self) -> &Arc<HostAuthorityRegistry> {
        &self.authority
    }

    pub fn connection_identity(&self) -> ConnectionIdentity {
        self.session_client.identity()
    }

    pub fn invalidation(&self) -> ConnectionInvalidation {
        self.session_client.invalidation()
    }

    pub fn m4ce_identity(&self) -> &(String, String, String) {
        self.m4ce.identity()
    }

    pub fn published_dir(&self) -> &Path {
        &self.published_dir
    }

    pub fn staging_root(&self) -> &Path {
        &self.staging_root
    }

    pub fn published_artifact(&self) -> Option<&PublishedArtifact> {
        self.published_artifact.as_ref()
    }

    pub fn published_diagnostics(&self) -> &BTreeMap<String, Vec<PublishedDiag>> {
        &self.published_diagnostics
    }

    pub fn metrics(&self) -> &HostMetrics {
        &self.metrics
    }

    pub fn active_staging_dirs(&self) -> usize {
        self.owned_staging_dirs.lock().map(|g| g.len()).unwrap_or(0)
    }

    pub fn disk_staging_entries(&self) -> usize {
        std::fs::read_dir(&self.staging_root)
            .map(|rd| rd.filter_map(Result::ok).count())
            .unwrap_or(0)
    }

    pub fn open_session(&mut self, owner: &str) -> Result<SessionHandle, ComponentSessionError> {
        Ok(self.session_client.open_session(owner)?)
    }

    pub fn close_session(
        &mut self,
        session: &mut SessionHandle,
    ) -> Result<(), ComponentSessionError> {
        let sess_id = session.identity();
        self.closed_sessions
            .insert(format!("{}:{}", sess_id.owner, sess_id.wire_token));
        let _ = self.session_client.close_session(session)?;
        Ok(())
    }

    /// Record a session identity as closed so any in-flight verification or
    /// publication for that session is immediately revoked before atomic swap.
    pub fn close_session_by_identity(&mut self, sess_id: &SessionIdentity) {
        self.closed_sessions
            .insert(format!("{}:{}", sess_id.owner, sess_id.wire_token));
    }

    pub fn read_hold(
        &mut self,
        hold: &ResultHold,
    ) -> Result<ServiceDiagnosticEnvelope, ComponentSessionError> {
        Ok(self.session_client.read_hold(hold)?)
    }

    pub fn session_stats(&mut self) -> Result<SessionStats, ComponentSessionError> {
        Ok(self.session_client.stats()?)
    }

    /// Reap the old `M5PS/1` process tree, invalidate its `ConnectionInvalidation`
    /// signal (instantly invalidating all old PLAN-1478 permits), and spawn a
    /// fresh persistent connection with a strictly newer `connection_gen`.
    pub fn reconnect(&mut self) -> Result<ConnectionIdentity, ComponentSessionError> {
        let id = self.session_client.reconnect()?;
        self.checked_cache
            .retain(|k, _| k.connection_gen == id.connection_gen);
        self.closed_sessions.clear();
        Ok(id)
    }

    /// Submit a check asynchronously (`M5PS/1 op=submit`) for cancellation and
    /// late-arrival testing.
    pub fn submit_project_check(
        &mut self,
        session: &mut SessionHandle,
        req: &ComponentGenRequest,
    ) -> Result<PendingCheck, ComponentSessionError> {
        let snap = req.to_m5ps_snapshot();
        Ok(self.session_client.submit(session, &snap)?)
    }

    /// Cancel an in-flight `PendingCheck` (revokes local publish eligibility
    /// immediately AND notifies `M5PS/1`).
    pub fn cancel_project_check(
        &mut self,
        session: &mut SessionHandle,
        pending: &mut PendingCheck,
    ) -> Result<(), ComponentSessionError> {
        self.cancelled_requests
            .insert(pending.binding().request_id().to_string());
        let _ = self.session_client.cancel(session, pending)?;
        Ok(())
    }

    /// Attempt to complete a previously submitted `PendingCheck` into a staged
    /// candidate. Cancelled or late arrivals are refused before any generation,
    /// execution, or publication can occur.
    pub fn complete_to_candidate(
        &mut self,
        session: &mut SessionHandle,
        pending: PendingCheck,
        cur_req: &ComponentGenRequest,
        cancel_flag: bool,
    ) -> Result<PrepareOutcome, ComponentSessionError> {
        let req_id = pending.binding().request_id().to_string();
        if cancel_flag || pending.is_publish_revoked() || self.cancelled_requests.contains(&req_id)
        {
            self.cancelled_requests.insert(req_id.clone());
        }
        let cur_snap = cur_req.to_m5ps_snapshot();
        let outcome = self.session_client.complete(
            session,
            pending,
            &cur_snap,
            cur_req.expected_frontend_override.as_deref(),
            cancel_flag,
        )?;
        self.metrics.m5ps_checks += 1;
        match outcome {
            CheckOutcome::Refused(refusal) => {
                self.metrics.preserved_on_failure += 1;
                Err(ComponentSessionError::ProjectCheckRefused {
                    code: refusal
                        .envelope
                        .error_code
                        .clone()
                        .unwrap_or_else(|| refusal.frame_code.clone()),
                    rc: refusal.rc,
                    terminal: refusal.terminal,
                    message: format!(
                        "M5PS complete refused (op={}, rc={}, terminal={:?})",
                        refusal.op, refusal.rc, refusal.terminal
                    ),
                })
            }
            CheckOutcome::Published(pub_check) => {
                if self.cancelled_requests.contains(&req_id) {
                    self.metrics.preserved_on_failure += 1;
                    return Err(ComponentSessionError::CancelledOrStale {
                        code: "m6.cancelled-late-arrival",
                        message: format!(
                            "request `{req_id}` was cancelled before completion; refusing generation/publication"
                        ),
                    });
                }
                if pub_check.envelope.terminal == ServiceTerminalKind::SourceDiagnostic {
                    self.published_diagnostics = pub_check.per_file_diags.clone();
                    self.metrics.preserved_on_failure += 1;
                    return Ok(PrepareOutcome::DiagnosticsOnly {
                        per_file_diags: pub_check.per_file_diags.clone(),
                        result_ref: pub_check.result_ref,
                        envelope: pub_check.envelope.clone(),
                        published: pub_check,
                    });
                }
                self.published_diagnostics = pub_check.per_file_diags.clone();
                let hold = self.session_client.hold(session)?;
                let cand =
                    self.generate_candidate_from_checked(session, &pub_check, hold, cur_req)?;
                Ok(PrepareOutcome::Candidate(cand))
            }
        }
    }

    /// Mark a request ID as cancelled locally so any late-arriving completion
    /// or publication is rejected.
    pub fn mark_request_cancelled(&mut self, request_id: &str) {
        self.cancelled_requests.insert(request_id.to_string());
    }

    /// Step 1: Run `M5PS/1` project check on the exact component snapshot.
    /// Diagnostics from check may be published, but failed checks NEVER become
    /// executable candidates.
    pub fn check_project(
        &mut self,
        session: &mut SessionHandle,
        req: &ComponentGenRequest,
    ) -> Result<ProjectCheckStep, ComponentSessionError> {
        let snap = req.to_m5ps_snapshot();
        let outcome = self.session_client.check(session, &snap)?;
        self.metrics.m5ps_checks += 1;
        match outcome {
            CheckOutcome::Refused(refusal) => {
                self.metrics.preserved_on_failure += 1;
                Err(ComponentSessionError::ProjectCheckRefused {
                    code: refusal
                        .envelope
                        .error_code
                        .clone()
                        .unwrap_or_else(|| refusal.frame_code.clone()),
                    rc: refusal.rc,
                    terminal: refusal.terminal,
                    message: format!(
                        "M5PS check refused (op={}, rc={}, terminal={:?})",
                        refusal.op, refusal.rc, refusal.terminal
                    ),
                })
            }
            CheckOutcome::Published(pub_check) => {
                self.published_diagnostics = pub_check.per_file_diags.clone();
                if pub_check.envelope.terminal == ServiceTerminalKind::SourceDiagnostic {
                    self.metrics.preserved_on_failure += 1;
                    return Ok(ProjectCheckStep::DiagnosticsOnly {
                        per_file_diags: pub_check.per_file_diags.clone(),
                        result_ref: pub_check.result_ref,
                        envelope: pub_check.envelope.clone(),
                        published: pub_check,
                    });
                }
                let hold = self.session_client.hold(session)?;
                Ok(ProjectCheckStep::Clean {
                    published: pub_check,
                    hold,
                })
            }
        }
    }

    /// Step 2+3: Given a clean `M5PS/1` check and its read-only `ResultHold`,
    /// validate ALL identity axes BEFORE consulting the cache, obtain checked
    /// events from `M4CE/1` (or verified cache hit), run pure `RustGenerator`,
    /// stage into an isolated temporary directory, compile against the headless
    /// harness, and compute manifest + `candidate_artifact_digest`.
    ///
    /// Pure generation NEVER executes the generated user component!
    pub fn generate_candidate_from_checked(
        &mut self,
        session: &SessionHandle,
        pub_check: &PublishableCheck,
        hold: ResultHold,
        req: &ComponentGenRequest,
    ) -> Result<StagedCandidate, ComponentSessionError> {
        // Wrap hold in Option so on any error path we release it cleanly.
        let mut hold_opt = Some(hold);
        let res = self.generate_candidate_inner(session, pub_check, &mut hold_opt, req);
        if res.is_err() {
            self.metrics.preserved_on_failure += 1;
            if let Some(h) = hold_opt.take() {
                let _ = h.release();
            }
        }
        res
    }

    fn generate_candidate_inner(
        &mut self,
        session: &SessionHandle,
        pub_check: &PublishableCheck,
        hold_opt: &mut Option<ResultHold>,
        req: &ComponentGenRequest,
    ) -> Result<StagedCandidate, ComponentSessionError> {
        let conn = self.session_client.identity();
        if !self.session_client.invalidation().is_valid() {
            return Err(ComponentSessionError::Session(
                ServiceSessionError::InvalidatedConnection {
                    connection_gen: conn.connection_gen,
                    reason: self
                        .session_client
                        .invalidation()
                        .invalidation_reason()
                        .unwrap_or_else(|| "connection invalidated".into()),
                },
            ));
        }
        // Validate ALL axes BEFORE consulting cache (PLAN-296 §5.2):
        // component, impl, connection, session, request, config, frontend,
        // package, entry, module_generation, file inventory, result_gen, and
        // M4CE identity.
        if session.connection_gen() != conn.connection_gen {
            return Err(ComponentSessionError::Session(
                ServiceSessionError::CrossConnectionHandle {
                    expected_gen: conn.connection_gen,
                    actual_gen: session.connection_gen(),
                    kind: "SessionHandle",
                },
            ));
        }
        let sess_id = session.identity();
        let active_session_id = format!("{}:{}", sess_id.owner, sess_id.wire_token);
        if session.is_closed()
            || session.is_desynced()
            || self.closed_sessions.contains(&active_session_id)
        {
            return Err(ComponentSessionError::Identity {
                code: "m6.session-state",
                message: "session is closed or desynced".into(),
            });
        }
        if session.impl_choice() != conn.impl_choice || session.wire_impl_id() != conn.wire_impl_id
        {
            return Err(ComponentSessionError::Identity {
                code: "m6.impl-mismatch",
                message: "session impl disagrees with active connection".into(),
            });
        }
        let hold = hold_opt
            .as_ref()
            .ok_or_else(|| ComponentSessionError::Identity {
                code: "m6.missing-hold",
                message: "result hold missing".into(),
            })?;
        if hold.connection_gen() != conn.connection_gen
            || hold.owner() != session.owner()
            || hold.request() != &pub_check.request
        {
            return Err(ComponentSessionError::Identity {
                code: "m6.hold-mismatch",
                message: "result hold disagrees with session/connection/request".into(),
            });
        }
        if hold.result_ref() != pub_check.result_ref {
            return Err(ComponentSessionError::Identity {
                code: "m6.result-gen-mismatch",
                message: format!(
                    "hold result {:?} differs from published result {:?}",
                    hold.result_ref(),
                    pub_check.result_ref
                ),
            });
        }
        if pub_check.envelope.terminal != ServiceTerminalKind::Success {
            return Err(ComponentSessionError::Identity {
                code: "m6.non-clean-check",
                message: "failed or diagnostic project check cannot become an executable candidate"
                    .into(),
            });
        }
        let want_config = req
            .expected_config_override
            .as_deref()
            .unwrap_or(CONFIG_COMPONENT);
        if want_config != CONFIG_COMPONENT || pub_check.request.config() != CONFIG_COMPONENT {
            return Err(ComponentSessionError::Identity {
                code: "m6.config-mismatch",
                message: format!("expected config `{CONFIG_COMPONENT}`, got `{want_config}`"),
            });
        }
        let want_frontend = req
            .expected_frontend_override
            .as_deref()
            .unwrap_or(&conn.frontend_identity);
        if want_frontend != conn.frontend_identity
            || pub_check.request.frontend() != conn.frontend_identity
        {
            return Err(ComponentSessionError::Identity {
                code: "m6.frontend-mismatch",
                message: format!(
                    "frontend mismatch: expected `{}`, got `{want_frontend}`",
                    conn.frontend_identity
                ),
            });
        }
        let want_req_id = req
            .expected_request_id_override
            .as_deref()
            .unwrap_or(&req.request_id);
        if want_req_id.is_empty()
            || want_req_id != req.request_id
            || pub_check.request.request_id() != req.request_id
        {
            return Err(ComponentSessionError::Identity {
                code: "m6.request-id-mismatch",
                message: format!(
                    "request_id mismatch: request=`{}`, expected=`{want_req_id}`, bound=`{}`",
                    req.request_id,
                    pub_check.request.request_id()
                ),
            });
        }
        if self.cancelled_requests.contains(&req.request_id) {
            return Err(ComponentSessionError::CancelledOrStale {
                code: "m6.cancelled",
                message: format!("request `{}` was cancelled", req.request_id),
            });
        }
        if pub_check.request.package() != req.package {
            return Err(ComponentSessionError::Identity {
                code: "m6.package-mismatch",
                message: format!(
                    "package mismatch: bound=`{}`, requested=`{}`",
                    pub_check.request.package(),
                    req.package
                ),
            });
        }
        if pub_check.request.entry() != req.entry {
            return Err(ComponentSessionError::Identity {
                code: "m6.entry-mismatch",
                message: format!(
                    "entry mismatch: bound=`{}`, requested=`{}`",
                    pub_check.request.entry(),
                    req.entry
                ),
            });
        }
        if req.module_generation < 1 {
            return Err(ComponentSessionError::Identity {
                code: "m6.invalid-generation",
                message: format!(
                    "module_generation must be >= 1, got {}",
                    req.module_generation
                ),
            });
        }
        // Verify exact same file inventory, versions, open epochs, lengths, and bytes!
        let bound_files = pub_check.request.files();
        if bound_files.len() != req.files.len() {
            return Err(ComponentSessionError::Identity {
                code: "m6.file-inventory-mismatch",
                message: "file inventory length differs from M5PS/1 snapshot".into(),
            });
        }
        let mut cache_files = Vec::with_capacity(req.files.len());
        let mut m4ce_files = Vec::with_capacity(req.files.len());
        for (bf, af) in bound_files.iter().zip(req.files.iter()) {
            let hash = af.bytes_blake3();
            if bf.name != af.name
                || bf.version != af.version
                || bf.epoch != af.epoch
                || bf.byte_len != af.bytes.len()
                || bf.blake3 != hash
            {
                return Err(ComponentSessionError::Identity {
                    code: "m6.file-snapshot-mismatch",
                    message: format!(
                        "file `{}` differs between M5PS/1 snapshot and generation request",
                        af.name
                    ),
                });
            }
            if af.epoch != req.module_generation {
                return Err(ComponentSessionError::Identity {
                    code: "m6.epoch-generation-mismatch",
                    message: format!(
                        "file `{}` epoch {} differs from module_generation {}",
                        af.name, af.epoch, req.module_generation
                    ),
                });
            }
            cache_files.push((af.name.clone(), af.version, af.epoch, af.bytes.len(), hash));
            m4ce_files.push((af.name.clone(), af.version, af.epoch, af.bytes.clone()));
        }
        let want_m4ce_id = req
            .expected_m4ce_identity_override
            .as_ref()
            .unwrap_or_else(|| self.m4ce.identity());
        if want_m4ce_id != self.m4ce.identity() {
            return Err(ComponentSessionError::Identity {
                code: "m6.m4ce-identity-mismatch",
                message: "expected M4CE identity disagrees with prepared M4CE producer".into(),
            });
        }
        self.m4ce.verify_current_identity()?;

        let cache_key = ComponentCacheKey {
            component: req.component.clone(),
            impl_choice: format!("{}/{}", conn.impl_choice, conn.wire_impl_id),
            connection_gen: conn.connection_gen,
            session_token: session.wire_token(),
            session_owner: session.owner().to_string(),
            config: conn.config.clone(),
            frontend_identity: conn.frontend_identity.clone(),
            m4ce_identity: want_m4ce_id.clone(),
            package: req.package.clone(),
            entry: req.entry.clone(),
            module_generation: req.module_generation,
            result_gen: pub_check.result_ref.gen,
            files: cache_files,
        };

        let (report, m4ce_snapshot, cache_hit) = if let Some(ref override_report) =
            req.override_checked_report
        {
            (override_report.clone(), "override".to_string(), false)
        } else if let Some((cached_report, cached_snap)) =
            self.checked_cache.get(&cache_key).cloned()
        {
            // Re-verify current identity even on cache hit!
            self.m4ce.verify_current_identity()?;
            if !self.session_client.invalidation().is_valid()
                || cached_report.component != req.component
                || cached_report.module_generation != req.module_generation
                || cached_report.package.as_deref() != Some(req.package.as_str())
            {
                return Err(ComponentSessionError::Identity {
                    code: "m6.cache-reverify-failed",
                    message: "cached checked report failed current-identity re-verification".into(),
                });
            }
            self.metrics.cache_hits += 1;
            (cached_report, cached_snap, true)
        } else {
            let (report, snap, _raw) = self.m4ce.check_snapshot_files(
                &req.request_id,
                &req.package,
                &req.entry,
                &req.component,
                &req.instance_id,
                req.module_generation,
                &m4ce_files,
                want_m4ce_id,
            )?;
            self.metrics.m4ce_calls += 1;
            self.checked_cache
                .insert(cache_key, (report.clone(), snap.clone()));
            (report, snap, false)
        };

        if req.inject_failure == Some(InjectedFailure::Generation) {
            return Err(ComponentSessionError::Generation {
                code: "m6.injected-generation-failure".into(),
                message: "injected pure generation failure (previous good artifact preserved)"
                    .into(),
            });
        }

        // Pure Rust generation inside auto-ui-compiler (ZERO tool spawning!).
        let entry_source = req.entry_source()?;
        let entry_file = req
            .files
            .iter()
            .find(|f| f.name == req.entry)
            .expect("entry checked above");
        let (generated_rust, receipts) = generate_rust_from_bound_report(
            entry_source,
            &req.entry,
            entry_file.version,
            req.module_generation,
            &req.component,
            want_m4ce_id.clone(),
            report,
            req.eval_probe,
        )?;
        self.metrics.generations_succeeded += 1;

        // Isolated candidate staging directory.
        let seq = NEXT_STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
        let safe_req: String = req
            .request_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let staging_dir = self.staging_root.join(format!("cand-{seq}-{safe_req}"));
        std::fs::create_dir_all(&staging_dir).map_err(|e| {
            ComponentSessionError::Io(format!(
                "create staging dir `{}`: {e}",
                staging_dir.display()
            ))
        })?;
        self.owned_staging_dirs
            .lock()
            .expect("owned staging dirs mutex")
            .insert(staging_dir.clone());

        let cleanup_on_err = |dir: &Path, set: &Arc<Mutex<BTreeSet<PathBuf>>>| {
            let _ = std::fs::remove_dir_all(dir);
            if let Ok(mut g) = set.lock() {
                g.remove(dir);
            }
        };

        let widget_code = if req.inject_failure == Some(InjectedFailure::Compile) {
            format!("{generated_rust}\nconst __M6_INJECTED_COMPILE_ERROR: i32 = \"broken\";\n")
        } else {
            generated_rust.clone()
        };
        let driver_steps = if req.inject_failure == Some(InjectedFailure::Run) {
            format!(
                "{}\n    panic!(\"m6 injected runtime verification failure\");\n",
                req.driver_steps
            )
        } else {
            req.driver_steps.clone()
        };
        let main_code = build_headless_driver_source(&req.component, &driver_steps);
        let widget_path = staging_dir.join("widget.rs");
        let main_path = staging_dir.join("main.rs");
        let bin_path = staging_dir.join("component");

        if let Err(e) = std::fs::write(&widget_path, &widget_code)
            .and_then(|_| std::fs::write(&main_path, &main_code))
        {
            cleanup_on_err(&staging_dir, &self.owned_staging_dirs);
            return Err(ComponentSessionError::Io(format!(
                "write staged sources in `{}`: {e}",
                staging_dir.display()
            )));
        }

        // Compile staged candidate against the pre-prepared headless harness rlib.
        let compile_started = Instant::now();
        let rlib = self.harness_dir.join("libauto_ui_runtime.rlib");
        let rustc = std::process::Command::new("rustc")
            .args([
                "--edition",
                "2021",
                "--crate-name",
                "m6_component",
                "--crate-type",
                "bin",
                "-L",
            ])
            .arg(&self.harness_dir)
            .arg("--extern")
            .arg(format!("auto_ui_runtime={}", rlib.display()))
            .arg("-A")
            .arg("warnings")
            .arg(&main_path)
            .arg("-o")
            .arg(&bin_path)
            .output()
            .map_err(|e| {
                cleanup_on_err(&staging_dir, &self.owned_staging_dirs);
                ComponentSessionError::Io(format!("spawn rustc: {e}"))
            })?;
        let compile_elapsed = compile_started.elapsed();
        if !rustc.status.success() {
            cleanup_on_err(&staging_dir, &self.owned_staging_dirs);
            return Err(ComponentSessionError::Compile {
                exit_code: rustc.status.code().unwrap_or(-1),
                stderr: String::from_utf8_lossy(&rustc.stderr).into_owned(),
            });
        }

        // Compute per-file SHA-256 and candidate_artifact_digest.
        let mut files_map = BTreeMap::new();
        for fname in ["widget.rs", "main.rs", "component"] {
            let p = staging_dir.join(fname);
            let bytes = std::fs::read(&p).map_err(|e| {
                cleanup_on_err(&staging_dir, &self.owned_staging_dirs);
                ComponentSessionError::Io(format!("read staged `{}`: {e}", p.display()))
            })?;
            files_map.insert(
                fname.to_string(),
                PublishedFileDigest {
                    bytes: bytes.len(),
                    sha256: sha256_hex(&bytes),
                },
            );
        }
        let candidate_artifact_digest = compute_candidate_artifact_digest(&files_map);
        let source_snapshot_hash = compute_project_snapshot_hash(
            &req.package,
            &req.entry,
            CONFIG_COMPONENT,
            &conn.frontend_identity,
            req.module_generation,
            &req.files,
        );
        let sess_id = session.identity();
        let manifest = PublishedManifest {
            schema: ARTIFACT_MANIFEST_SCHEMA.to_string(),
            component: req.component.clone(),
            instance_id: req.instance_id.clone(),
            package: req.package.clone(),
            entry: req.entry.clone(),
            request_id: req.request_id.clone(),
            module_generation: req.module_generation,
            result_gen: pub_check.result_ref.gen,
            connection_gen: conn.connection_gen,
            session_id: format!("{}:{}", sess_id.owner, sess_id.wire_token),
            open_gen: req.open_gen,
            source_snapshot_hash,
            candidate_artifact_digest,
            files: files_map,
        };
        let manifest_json = serde_json::to_vec_pretty(&manifest).map_err(|e| {
            cleanup_on_err(&staging_dir, &self.owned_staging_dirs);
            ComponentSessionError::Io(format!("encode manifest: {e}"))
        })?;
        std::fs::write(staging_dir.join("manifest.json"), &manifest_json).map_err(|e| {
            cleanup_on_err(&staging_dir, &self.owned_staging_dirs);
            ComponentSessionError::Io(format!("write manifest: {e}"))
        })?;

        Ok(StagedCandidate {
            staging_dir,
            owned_staging_dirs: Arc::clone(&self.owned_staging_dirs),
            promoted: false,
            result_hold: hold_opt.take(),
            request_binding: pub_check.request.clone(),
            manifest,
            generated_rust,
            receipts,
            compile_elapsed,
            m4ce_snapshot,
            cache_hit,
        })
    }

    /// Combined Step 1 + Step 2 + Step 3: check with `M5PS/1`, and if clean,
    /// generate and stage the compiled candidate without executing it.
    pub fn prepare_candidate(
        &mut self,
        session: &mut SessionHandle,
        req: &ComponentGenRequest,
    ) -> Result<PrepareOutcome, ComponentSessionError> {
        match self.check_project(session, req)? {
            ProjectCheckStep::DiagnosticsOnly {
                published,
                per_file_diags,
                result_ref,
                envelope,
            } => Ok(PrepareOutcome::DiagnosticsOnly {
                published,
                per_file_diags,
                result_ref,
                envelope,
            }),
            ProjectCheckStep::Clean { published, hold } => {
                let candidate =
                    self.generate_candidate_from_checked(session, &published, hold, req)?;
                Ok(PrepareOutcome::Candidate(candidate))
            }
        }
    }

    /// Step 4 + Step 5: Verify PLAN-1478 `ComponentVerifyProduct` permit
    /// (bound to exact `candidate_artifact_digest`), execute the staged
    /// headless component binary, re-verify request currency and permit via
    /// `verify_for_publish`, and atomically replace `published_dir`.
    ///
    /// On ANY failure (revocation, wrong digest, wrong operation, disconnect,
    /// run failure, late arrival, or stale generation), the previous published
    /// good artifact is preserved byte-for-byte, the staging dir is removed,
    /// and the read-only `ResultHold` is released.
    pub fn verify_and_publish_candidate(
        &mut self,
        candidate: StagedCandidate,
        session: &SessionHandle,
        permit: &ServiceExecPermit,
        target: &PermitVerifyTarget,
    ) -> Result<PublishedVerification, ComponentSessionError> {
        self.verify_and_publish_candidate_with_hook(candidate, session, permit, target, None)
    }

    /// Same as [`verify_and_publish_candidate`], with an optional hook executed
    /// AFTER the candidate binary finishes and BEFORE `verify_for_publish`
    /// (for testing mid-flight revocation / cancellation / disconnect).
    pub fn verify_and_publish_candidate_with_hook(
        &mut self,
        mut candidate: StagedCandidate,
        session: &SessionHandle,
        permit: &ServiceExecPermit,
        target: &PermitVerifyTarget,
        before_publish_hook: Option<Box<dyn FnOnce(&mut M6ComponentHost)>>,
    ) -> Result<PublishedVerification, ComponentSessionError> {
        let res = self.verify_and_publish_inner(
            &mut candidate,
            session,
            permit,
            target,
            before_publish_hook,
        );
        if res.is_err() {
            if !candidate.promoted {
                self.metrics.preserved_on_failure += 1;
            }
            if let Some(hold) = candidate.result_hold.take() {
                let _ = hold.release();
            }
            candidate.cleanup_staging_dir();
        }
        res
    }

    fn verify_and_publish_inner(
        &mut self,
        candidate: &mut StagedCandidate,
        session: &SessionHandle,
        permit: &ServiceExecPermit,
        target: &PermitVerifyTarget,
        before_publish_hook: Option<Box<dyn FnOnce(&mut M6ComponentHost)>>,
    ) -> Result<PublishedVerification, ComponentSessionError> {
        let conn = self.session_client.identity();
        if !self.session_client.invalidation().is_valid() {
            return Err(ComponentSessionError::Session(
                ServiceSessionError::InvalidatedConnection {
                    connection_gen: conn.connection_gen,
                    reason: self
                        .session_client
                        .invalidation()
                        .invalidation_reason()
                        .unwrap_or_else(|| "connection invalidated".into()),
                },
            ));
        }
        if session.connection_gen() != conn.connection_gen
            || candidate.manifest.connection_gen != conn.connection_gen
        {
            return Err(ComponentSessionError::Session(
                ServiceSessionError::CrossConnectionHandle {
                    expected_gen: conn.connection_gen,
                    actual_gen: candidate.manifest.connection_gen,
                    kind: "StagedCandidate",
                },
            ));
        }
        let sess_id = session.identity();
        let active_session_id = format!("{}:{}", sess_id.owner, sess_id.wire_token);
        if candidate.manifest.session_id != active_session_id {
            return Err(ComponentSessionError::Session(
                ServiceSessionError::CrossOwnerHandle {
                    expected_owner: active_session_id,
                    actual_owner: candidate.manifest.session_id.clone(),
                    kind: "StagedCandidate",
                },
            ));
        }
        if session.is_closed()
            || session.is_desynced()
            || self
                .closed_sessions
                .contains(&candidate.manifest.session_id)
        {
            return Err(ComponentSessionError::CancelledOrStale {
                code: "m6.session-closed",
                message: format!(
                    "session `{}` is closed or desynced; verification execution refused",
                    candidate.manifest.session_id
                ),
            });
        }
        if self
            .cancelled_requests
            .contains(&candidate.manifest.request_id)
        {
            return Err(ComponentSessionError::CancelledOrStale {
                code: "m6.cancelled",
                message: format!(
                    "request `{}` was cancelled before verification execution",
                    candidate.manifest.request_id
                ),
            });
        }
        if candidate.manifest.module_generation < self.latest_published_generation
            || (candidate.manifest.module_generation == self.latest_published_generation
                && candidate.manifest.result_gen < self.latest_published_result_gen)
        {
            return Err(ComponentSessionError::CancelledOrStale {
                code: "m6.stale-candidate",
                message: format!(
                    "candidate (gen={}, result_gen={}) is older than published (gen={}, result_gen={})",
                    candidate.manifest.module_generation,
                    candidate.manifest.result_gen,
                    self.latest_published_generation,
                    self.latest_published_result_gen
                ),
            });
        }
        // Re-verify full staged manifest and files on disk before authorizing execution.
        let staged_snap = snapshot_published_dir(&candidate.staging_dir)?;
        if staged_snap.manifest != candidate.manifest {
            return Err(ComponentSessionError::Identity {
                code: "m6.candidate-tampered",
                message: "staged candidate manifest changed on disk before verification".into(),
            });
        }
        // Derive the exact expected PLAN-1478 target from the staged candidate
        // and active session, validating EVERY axis of caller-supplied `target`.
        let expected_target = candidate.verify_target(&sess_id);
        validate_target_against_manifest(
            target,
            &candidate.manifest,
            Some(expected_target.impl_choice),
            Some(&expected_target.holder),
        )?;
        if target != &expected_target {
            return Err(ComponentSessionError::Identity {
                code: "m6.target-mismatch",
                message: "caller-supplied PermitVerifyTarget differs from candidate-derived target"
                    .into(),
            });
        }

        // Pre-execution PLAN-1478 permit consumption (denial => ZERO execution!).
        let consume_receipt = self.authority.consume(permit, &expected_target)?;

        // Execute the compiled headless candidate binary.
        let bin = candidate.staging_dir.join("component");
        let run_output = run_compiled_binary(&bin)?;
        self.metrics.verifications_executed += 1;
        if run_output.exit_code != 0 {
            return Err(ComponentSessionError::RunFailed {
                exit_code: run_output.exit_code,
                stdout: run_output.stdout,
                stderr: run_output.stderr,
            });
        }

        // Optional hook to simulate mid-flight cancellation/revocation/close/disconnect
        // after execution finishes and before atomic publication.
        if let Some(hook) = before_publish_hook {
            hook(self);
        }

        // Post-run pre-publish re-verification!
        if !self.session_client.invalidation().is_valid() {
            return Err(ComponentSessionError::Session(
                ServiceSessionError::InvalidatedConnection {
                    connection_gen: conn.connection_gen,
                    reason: self
                        .session_client
                        .invalidation()
                        .invalidation_reason()
                        .unwrap_or_else(|| "connection invalidated before publish".into()),
                },
            ));
        }
        if session.is_closed()
            || session.is_desynced()
            || self
                .closed_sessions
                .contains(&candidate.manifest.session_id)
        {
            return Err(ComponentSessionError::CancelledOrStale {
                code: "m6.session-closed-before-publish",
                message: format!(
                    "session `{}` closed before atomic publication",
                    candidate.manifest.session_id
                ),
            });
        }
        if self
            .cancelled_requests
            .contains(&candidate.manifest.request_id)
        {
            return Err(ComponentSessionError::CancelledOrStale {
                code: "m6.cancelled-before-publish",
                message: format!(
                    "request `{}` was cancelled before atomic publication",
                    candidate.manifest.request_id
                ),
            });
        }
        if candidate.manifest.module_generation < self.latest_published_generation
            || (candidate.manifest.module_generation == self.latest_published_generation
                && candidate.manifest.result_gen < self.latest_published_result_gen)
        {
            return Err(ComponentSessionError::CancelledOrStale {
                code: "m6.stale-before-publish",
                message: format!(
                    "candidate (gen={}, result_gen={}) superseded by (gen={}, result_gen={}) before publish",
                    candidate.manifest.module_generation,
                    candidate.manifest.result_gen,
                    self.latest_published_generation,
                    self.latest_published_result_gen
                ),
            });
        }
        let publish_receipt = self
            .authority
            .verify_for_publish(permit, &expected_target)?;

        // Atomic directory publication (never overwrites published output in place).
        atomic_replace_dir(&candidate.staging_dir, &self.published_dir)?;
        candidate.promoted = true;
        if let Ok(mut g) = candidate.owned_staging_dirs.lock() {
            g.remove(&candidate.staging_dir);
        }
        let artifact = PublishedArtifact::reopen(&self.published_dir)?;
        self.latest_published_generation = artifact.manifest.module_generation;
        self.latest_published_result_gen = artifact.manifest.result_gen;
        self.published_artifact = Some(artifact.clone());
        self.metrics.atomic_publications += 1;
        if let Some(hold) = candidate.result_hold.take() {
            let _ = hold.release()?;
        }

        Ok(PublishedVerification {
            artifact,
            run_output,
            consume_receipt,
            publish_receipt,
        })
    }

    /// Gracefully shut down the `M5PS/1` persistent service and verify clean exit.
    pub fn shutdown(self) -> SessionDropReport {
        self.session_client.shutdown()
    }
}

// ---------------------------------------------------------------------------
// Internal helpers: compiler handoff, headless driver, execution, atomic swap
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn generate_rust_from_bound_report(
    source: &str,
    file_name: &str,
    file_version: i64,
    module_generation: i64,
    widget: &str,
    identity: (String, String, String),
    report: CheckedReport,
    eval_probe: bool,
) -> Result<(String, Vec<CheckedSendReceipt>), ComponentSessionError> {
    RustGenerator::clear_project_caches();
    let ast = parse_ui(source).map_err(|e| ComponentSessionError::Generation {
        code: "m6.parse-ui".into(),
        message: format!("parse_ui failed: {e}"),
    })?;
    let decl = ast
        .domain_stmts()
        .find_map(|s| match s {
            auto_ui_dialect::UiStmt::WidgetDecl(d) if d.name.as_str() == widget => Some(d),
            _ => None,
        })
        .ok_or_else(|| ComponentSessionError::Generation {
            code: "m6.widget-not-found".into(),
            message: format!("widget `{widget}` not found in `{file_name}`"),
        })?;
    let extracted =
        extract_widget_from_decl(decl).map_err(|e| ComponentSessionError::Generation {
            code: "m6.extract-widget".into(),
            message: format!("extract_widget_from_decl failed: {e}"),
        })?;
    let provider = Rc::new(PreVerifiedEventSource {
        expected_component: widget.to_string(),
        expected_generation: module_generation,
        expected_identity: identity.clone(),
        expected_source_len: source.len(),
        report,
    });
    let mut gen = RustGenerator::new();
    gen.enable_checked_events(CheckedEventInput {
        source: Rc::from(source),
        file_name: file_name.to_string(),
        file_version,
        module_generation,
        identity,
        provider,
        eval_probe: if eval_probe {
            Some("__m4_eval_probe".into())
        } else {
            None
        },
    });
    match gen.generate_rust(&extracted) {
        Ok(code) => Ok((code, gen.checked_event_receipts())),
        Err(e) => Err(ComponentSessionError::Generation {
            code: "m6.checked-codegen".into(),
            message: e.to_string(),
        }),
    }
}

/// Generate default RACE Rust output (NO session, NO checked-event provider,
/// ZERO tool invocations) for V-04 byte-for-byte compatibility comparison.
pub fn generate_default_race_rust(
    source: &str,
    widget: &str,
) -> Result<String, ComponentSessionError> {
    RustGenerator::clear_project_caches();
    let ast = parse_ui(source).map_err(|e| ComponentSessionError::Generation {
        code: "m6.parse-ui".into(),
        message: format!("parse_ui failed: {e}"),
    })?;
    let decl = ast
        .domain_stmts()
        .find_map(|s| match s {
            auto_ui_dialect::UiStmt::WidgetDecl(d) if d.name.as_str() == widget => Some(d),
            _ => None,
        })
        .ok_or_else(|| ComponentSessionError::Generation {
            code: "m6.widget-not-found".into(),
            message: format!("widget `{widget}` not found"),
        })?;
    let extracted =
        extract_widget_from_decl(decl).map_err(|e| ComponentSessionError::Generation {
            code: "m6.extract-widget".into(),
            message: format!("extract_widget_from_decl failed: {e}"),
        })?;
    let mut gen = RustGenerator::new();
    let code = gen
        .generate_rust(&extracted)
        .map_err(|e| ComponentSessionError::Generation {
            code: "m6.default-codegen".into(),
            message: e.to_string(),
        })?;
    assert!(
        gen.checked_event_receipts().is_empty(),
        "default RACE generation must never attach checked-event receipts"
    );
    Ok(code)
}

fn build_headless_driver_source(widget: &str, steps: &str) -> String {
    format!(
        r#"extern crate auto_ui_runtime;
#[path = "widget.rs"]
mod widget;
use auto_ui_runtime::App;

static PROBES: std::sync::Mutex<std::collections::BTreeMap<i64, u64>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

pub fn __m4_eval_probe(tag: i64) {{
    *PROBES.lock().unwrap().entry(tag).or_insert(0) += 1;
}}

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
    let app = auto_ui_runtime::app(auto_ui_runtime::mount(widget::{widget}::new()));
    app.render();
{steps}
    println!("state {{:?}}", app.state());
    println!("dispatched {{}}", app.dispatched());
}}
"#
    )
}

fn run_compiled_binary(bin: &Path) -> Result<ComponentRunOutput, ComponentSessionError> {
    let started = Instant::now();
    let out = std::process::Command::new(bin)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|e| {
            ComponentSessionError::Io(format!("run compiled component `{}`: {e}", bin.display()))
        })?;
    Ok(ComponentRunOutput {
        exit_code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        elapsed: started.elapsed(),
    })
}

/// Atomically replace `target_dir` with `staged_dir` using same-parent sibling
/// renames and backup rollback on error. Never modifies `target_dir` in place.
fn atomic_replace_dir(staged_dir: &Path, target_dir: &Path) -> Result<(), ComponentSessionError> {
    let parent = target_dir.parent().ok_or_else(|| {
        ComponentSessionError::Io(format!(
            "target dir `{}` has no parent",
            target_dir.display()
        ))
    })?;
    std::fs::create_dir_all(parent)
        .map_err(|e| ComponentSessionError::Io(format!("create `{}`: {e}", parent.display())))?;
    let seq = NEXT_STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
    let next_sibling = parent.join(format!(".pub-next-{seq}"));
    let backup_sibling = parent.join(format!(".pub-backup-{seq}"));
    let _ = std::fs::remove_dir_all(&next_sibling);
    let _ = std::fs::remove_dir_all(&backup_sibling);

    std::fs::rename(staged_dir, &next_sibling).map_err(|e| {
        ComponentSessionError::Io(format!(
            "move staged `{}` -> `{}`: {e}",
            staged_dir.display(),
            next_sibling.display()
        ))
    })?;

    let had_old = target_dir.exists();
    if had_old {
        if let Err(e) = std::fs::rename(target_dir, &backup_sibling) {
            let _ = std::fs::rename(&next_sibling, staged_dir);
            return Err(ComponentSessionError::Io(format!(
                "backup existing `{}`: {e}",
                target_dir.display()
            )));
        }
    }

    if let Err(e) = std::fs::rename(&next_sibling, target_dir) {
        if had_old {
            let _ = std::fs::rename(&backup_sibling, target_dir);
        }
        let _ = std::fs::rename(&next_sibling, staged_dir);
        return Err(ComponentSessionError::Io(format!(
            "atomic swap `{}` -> `{}`: {e}",
            next_sibling.display(),
            target_dir.display()
        )));
    }

    if had_old {
        let _ = std::fs::remove_dir_all(&backup_sibling);
    }
    Ok(())
}
