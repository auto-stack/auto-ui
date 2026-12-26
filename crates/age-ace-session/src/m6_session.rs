//! PLAN-295 (M6 B6): Explicit AGE session over persistent `M5PS/1` project
//! sessions (PLAN-1475), `M4CE/1` published ABC artifacts, host-owned
//! `HostAuthorityRegistry` execution permits (PLAN-1478), and in-process
//! `InProcessServiceHost` execution (PLAN-1476).
//!
//! Architectural invariants:
//! * Default `AgeSession::open` (RACE) and UI-290 `AgeSession::open_checked`
//!   (single-shot M4 check + AV scenario) stay 100% unchanged and unaffected.
//! * `age_session_core.rs` remains free of external crate dependencies so the
//!   driver's `include!` path is untouched.
//! * Consumes ONLY neutral contracts from `auto-host-runtime` and
//!   `auto-lang-ace-host::inprocess_service` — NEVER reconstructs private AV
//!   layouts (`ProgramSnapshot` / `AvValue`) in `auto-ui`.
//! * NEVER calls local RACE recompilation (`compile_age_package_with_scenario`)
//!   and NEVER mints or fabricates `ServiceExecPermit` from check success or
//!   test/env flags.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use ace_core::source::age_component::InitialValue;
use auto_host_runtime::ace_impl::AceImplChoice;
use auto_host_runtime::inprocess_contract::{
    blake3_hex, DispatchBudget, InProcessServiceMetrics, InstanceTicket, PublisherIdentity,
    ResultTransferPolicy, ServiceArg, ServiceValue,
};
use auto_host_runtime::service_authority::{
    HostAuthorityRegistry, PermitGrantRequest, PermitOperation, PermitVerifyTarget,
    ServiceExecPermit,
};
use auto_host_runtime::service_diagnostic::{
    ByteSpan, PublishIntent, RequestCorrelation, ServiceDiagItem, ServiceDiagSource,
    ServiceDiagnosticEnvelope, ServiceTerminalKind, SERVICE_DIAGNOSTIC_SCHEMA,
    SERVICE_DIAGNOSTIC_VERSION,
};
use auto_host_runtime::service_session::{
    is_hex64, CheckOutcome, ConnectionInvalidation, PreparedM5psFrontend, PublishableCheck,
    ReleaseOutcome, ResultHold, ServiceSessionClient, ServiceSessionConfig, SessionDropReport,
    SessionHandle, SessionIdentity, SessionProjectSnapshot, SessionSourceFile, SessionStats,
    CONFIG_COMPONENT, CONFIG_PACKAGE,
};
use auto_lang_ace_host::inprocess_service::{
    artifact_from_m4ce_publication, AdmittedServiceUnit, InProcessServiceHost, M4ceHandlerInput,
};
use serde_json::{json, Value};

use crate::checked_events::{CheckedIdentity, CHECKER as M4CE_CHECKER, PROTOCOL as M4CE_PROTOCOL};
use crate::{CheckedComponent, CheckedMessage, CheckedSlot};

pub const M6_EVENT_BACKEND: &str = "aace-m6/inprocess-abc";
pub const DEFAULT_M4CE_TIMEOUT_MS: u64 = 10_000;

static NEXT_M6_PID: AtomicU64 = AtomicU64::new(1);

// ---------------------------------------------------------------------------
// Error taxonomy & rejection stage classification
// ---------------------------------------------------------------------------

/// Stage where an M6 AGE session operation was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgeM6RejectStage {
    /// Missing, corrupt, stale, or mismatched prepared tools/frontends/config.
    Preparation,
    /// Protocol / source / snapshot / identity / ABC verification or admission.
    Verification,
    /// Pre-enqueue validation (ticket, target, message, arity, type, unsupported).
    /// Guaranteed 0 events enqueued and 0 dispatches.
    PreEnqueue,
    /// Dequeue, pre-dispatch, execution, or pre-commit gate (permit, revocation,
    /// stale generation/connection, AV trap/rollback). Guaranteed 0 new commits.
    InFlight,
    /// Session lifecycle refusal (closed/disconnected/shutdown).
    Lifecycle,
}

impl AgeM6RejectStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Preparation => "preparation",
            Self::Verification => "verification",
            Self::PreEnqueue => "pre-enqueue",
            Self::InFlight => "in-flight",
            Self::Lifecycle => "lifecycle",
        }
    }
}

impl fmt::Display for AgeM6RejectStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Structured named error returned by `AgeM6Session`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgeM6Error {
    pub stage: AgeM6RejectStage,
    pub code: String,
    pub message: String,
    pub diagnostics: Option<ServiceDiagnosticEnvelope>,
}

impl AgeM6Error {
    pub fn new(
        stage: AgeM6RejectStage,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            stage,
            code: code.into(),
            message: message.into(),
            diagnostics: None,
        }
    }

    pub fn with_diagnostics(mut self, envelope: ServiceDiagnosticEnvelope) -> Self {
        self.diagnostics = Some(envelope);
        self
    }
}

impl fmt::Display for AgeM6Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}: {}", self.stage, self.code, self.message)
    }
}

impl std::error::Error for AgeM6Error {}

// ---------------------------------------------------------------------------
// Pinned producer configuration (zero implicit compilation or RACE fallback)
// ---------------------------------------------------------------------------

/// Verified producer configuration pinning compiler, package, checker, config,
/// implementation choice, and prepared `M5PS/1` + `M4CE/1` artifacts.
#[derive(Debug, Clone)]
pub struct M6AgeProducerConfig {
    pub m5ps_tool: PathBuf,
    pub m5ps_frontend: PreparedM5psFrontend,
    pub m4ce_tool: PathBuf,
    pub m4ce_gen1: PathBuf,
    pub m4ce_identity: CheckedIdentity,
    pub snap_root: PathBuf,
    pub impl_choice: AceImplChoice,
    pub wire_impl_id: String,
    pub m4ce_timeout_ms: u64,
}

impl M6AgeProducerConfig {
    /// Load and strictly verify all prepared `M5PS/1` and `M4CE/1` artifacts.
    ///
    /// Accepts only AGE configurations (`rules-age-component-v1` or
    /// `rules-age-package-v1`); rejects ordinary/unknown configurations to prevent
    /// cross-profile substitution.
    pub fn new(
        m5ps_tool: impl Into<PathBuf>,
        m5ps_frontend_dir: impl AsRef<Path>,
        expected_config: &str,
        m4ce_tool: impl Into<PathBuf>,
        m4ce_gen1: impl Into<PathBuf>,
        m4ce_identity_file: impl AsRef<Path>,
        snap_root: impl Into<PathBuf>,
    ) -> Result<Self, AgeM6Error> {
        if expected_config != CONFIG_COMPONENT && expected_config != CONFIG_PACKAGE {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Preparation,
                "age.m6.config-unsupported",
                format!(
                    "expected `{CONFIG_COMPONENT}` or `{CONFIG_PACKAGE}`, got `{expected_config}`"
                ),
            ));
        }
        let m5ps_tool = m5ps_tool.into();
        if !m5ps_tool.is_file() {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Preparation,
                "PREPARATION MISSING",
                format!("M5PS_TOOL `{}` is not a file", m5ps_tool.display()),
            ));
        }
        let m5ps_frontend = PreparedM5psFrontend::load(m5ps_frontend_dir.as_ref(), expected_config)
            .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Preparation, e.code(), e.to_string()))?;
        let m4ce_tool = m4ce_tool.into();
        if !m4ce_tool.is_file() {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Preparation,
                "PREPARATION MISSING",
                format!("M4CE_TOOL `{}` is not a file", m4ce_tool.display()),
            ));
        }
        let m4ce_gen1 = m4ce_gen1.into();
        if !m4ce_gen1.is_absolute() {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Preparation,
                "PREPARATION CORRUPT",
                format!("M4CE_GEN1_DIR `{}` must be absolute", m4ce_gen1.display()),
            ));
        }
        if !m4ce_gen1.join("compile.manifest").is_file() {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Preparation,
                "PREPARATION MISSING",
                format!(
                    "M4CE_GEN1_DIR `{}` lacks compile.manifest",
                    m4ce_gen1.display()
                ),
            ));
        }
        let m4ce_identity = CheckedIdentity::read_file(m4ce_identity_file).map_err(|e| {
            AgeM6Error::new(AgeM6RejectStage::Preparation, "PREPARATION CORRUPT", e)
        })?;
        if !is_hex64(&m4ce_identity.compiler) || !is_hex64(&m4ce_identity.package) {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Preparation,
                "PREPARATION CORRUPT",
                "M4CE identity compiler/package must be 64-hex BLAKE3 digests",
            ));
        }
        Ok(Self {
            m5ps_tool,
            m5ps_frontend,
            m4ce_tool,
            m4ce_gen1,
            m4ce_identity,
            snap_root: snap_root.into(),
            impl_choice: AceImplChoice::Auto,
            wire_impl_id: "aace".to_string(),
            m4ce_timeout_ms: DEFAULT_M4CE_TIMEOUT_MS,
        })
    }

    pub fn with_m4ce_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.m4ce_timeout_ms = timeout_ms;
        self
    }

    pub fn config_id(&self) -> &str {
        &self.m5ps_frontend.config
    }
}

// ---------------------------------------------------------------------------
// Module inventory & independent dual-protocol snapshot recomputation
// ---------------------------------------------------------------------------

/// One author module tracked in the session's full module inventory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgeM6Module {
    /// Module stem/id (e.g. `"main"`).
    pub id: String,
    /// Author file name (e.g. `"main.at"`).
    pub file_name: String,
    /// Monotonic content version (>= 1).
    pub version: i64,
    /// Open epoch (>= 1; increments on reopen/reconnect).
    pub open_epoch: i64,
    /// Exact author UTF-8 source bytes.
    pub content: String,
}

impl AgeM6Module {
    pub fn new(
        id: impl Into<String>,
        version: i64,
        open_epoch: i64,
        content: impl Into<String>,
    ) -> Self {
        let id = id.into();
        let file_name = if id.ends_with(".at") {
            id.clone()
        } else {
            format!("{id}.at")
        };
        let stem = id.strip_suffix(".at").unwrap_or(&id).to_string();
        Self {
            id: stem,
            file_name,
            version,
            open_epoch,
            content: content.into(),
        }
    }

    pub fn content_blake3(&self) -> String {
        blake3_hex(self.content.as_bytes())
    }
}

/// Independent canonical hash of the author module inventory (names + bytes),
/// proving both `M5PS/1` and `M4CE/1` requests were built from the exact same
/// author source without comparing protocol-specific snapshot digests directly.
pub fn compute_author_inventory_digest(modules: &[AgeM6Module]) -> String {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"age-m6-author-inventory/1\n");
    for m in modules {
        buf.extend_from_slice(m.id.as_bytes());
        buf.push(0);
        buf.extend_from_slice(m.file_name.as_bytes());
        buf.push(0);
        buf.extend_from_slice(m.content.as_bytes());
        buf.push(0);
    }
    blake3_hex(&buf)
}

/// Independently recompute the `M4CE/1` snapshot digest (`m4ce-snapshot/1\n`)
/// from the exact file inventory, versions, `M4CE/1` epoch (`body_generation`),
/// and raw UTF-8 source bytes sent to `m4-checked-events`.
pub fn compute_m4ce_snapshot_digest(modules: &[AgeM6Module], m4ce_epoch: i64) -> String {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"m4ce-snapshot/1\n");
    for m in modules {
        buf.extend_from_slice(m.file_name.as_bytes());
        buf.push(0);
        buf.extend_from_slice(m.version.to_string().as_bytes());
        buf.push(0);
        buf.extend_from_slice(m4ce_epoch.to_string().as_bytes());
        buf.push(0);
        buf.extend_from_slice(m.content.as_bytes());
        buf.push(0);
    }
    blake3_hex(&buf)
}

fn validate_module_inventory(modules: &[AgeM6Module], entry: &str) -> Result<(), AgeM6Error> {
    if modules.is_empty() {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.modules-empty",
            "module inventory must not be empty",
        ));
    }
    let mut seen_ids = Vec::with_capacity(modules.len());
    let mut seen_files = Vec::with_capacity(modules.len());
    for m in modules {
        if m.id.trim().is_empty() || !m.file_name.ends_with(".at") {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.module-invalid",
                format!("invalid module `{}` / `{}`", m.id, m.file_name),
            ));
        }
        if m.version < 1 || m.open_epoch < 1 {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.module-version-invalid",
                format!(
                    "module `{}` version={} open_epoch={} must be >= 1",
                    m.id, m.version, m.open_epoch
                ),
            ));
        }
        if seen_ids.contains(&m.id.as_str()) || seen_files.contains(&m.file_name.as_str()) {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.module-duplicate",
                format!("duplicate module `{}` (`{}`)", m.id, m.file_name),
            ));
        }
        seen_ids.push(m.id.as_str());
        seen_files.push(m.file_name.as_str());
    }
    if !seen_ids.contains(&entry) {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.entry-missing",
            format!("entry module `{entry}` not found in inventory"),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Checked message / handler metadata, neutral args, tickets & telemetry
// ---------------------------------------------------------------------------

/// Checked handler metadata bound to an admitted `M4CE/1` ABC unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgeM6HandlerInfo {
    pub msg: String,
    pub row: i64,
    pub export_def_id: String,
    pub param_types: Vec<String>,
    /// True when all parameter lanes are supported by the in-process AGE event
    /// ABI (`int`/`i32`/`bool` or 0-arg unit message).
    pub runtime_supported: bool,
    pub unsupported_reason: Option<String>,
}

/// Neutral runtime event argument passed by the AGE host into `AgeM6Session`.
#[derive(Debug, Clone, PartialEq)]
pub enum AgeM6Arg {
    Int(i32),
    Int64(i64),
    Bool(bool),
    Str(String),
    Float(f32),
    Double(f64),
}

impl AgeM6Arg {
    pub fn lane_name(&self) -> &'static str {
        match self {
            Self::Int(_) | Self::Int64(_) => "int",
            Self::Bool(_) => "bool",
            Self::Str(_) => "str",
            Self::Float(_) => "float",
            Self::Double(_) => "double",
        }
    }
}

impl From<&InitialValue> for AgeM6Arg {
    fn from(value: &InitialValue) -> Self {
        match value {
            InitialValue::Int(n) => match i32::try_from(*n) {
                Ok(v) => Self::Int(v),
                Err(_) => Self::Int64(*n),
            },
            InitialValue::Bool(b) => Self::Bool(*b),
            InitialValue::Str(s) => Self::Str(s.clone()),
            InitialValue::Float(f) => Self::Float(*f),
            InitialValue::Double(d) => Self::Double(*d),
        }
    }
}

/// Generation- and instance-bound dispatch ticket minted by `AgeM6Session`.
///
/// Replacing an instance, swapping generations, reconnecting, or closing
/// immediately invalidates older tickets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgeM6DispatchTicket {
    pub session_pid: u64,
    pub connection_gen: u64,
    pub open_gen: u64,
    pub body_generation: u64,
    pub component: String,
    pub instance_id: String,
    pub instance_epoch: u64,
    pub m4ce_snapshot: String,
    pub abc_blake3: String,
}

/// Event admitted by pre-enqueue validation and waiting for authorized dequeue
/// and in-process execution.
#[derive(Debug, Clone, PartialEq)]
pub struct QueuedAgeEvent {
    pub queue_id: u64,
    pub ticket: AgeM6DispatchTicket,
    pub msg: String,
    pub args: Vec<AgeM6Arg>,
}

/// Witness record returned for every committed in-process dispatch.
#[derive(Debug, Clone, PartialEq)]
pub struct AgeM6DispatchRecord {
    pub instance_id: String,
    pub component: String,
    pub msg: String,
    pub export_def_id: String,
    pub abc_blake3: String,
    pub body_generation: u64,
    pub av_execution_seq: u64,
    pub steps: u64,
    pub globals_i32: Vec<i32>,
    pub globals: Vec<ServiceValue>,
}

/// Observable counters & provenance summary for an `AgeM6Session`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgeM6SessionMetrics {
    pub backend: &'static str,
    pub session_pid: u64,
    pub connection_gen: u64,
    pub open_gen: u64,
    pub body_generation: u64,
    pub component: String,
    pub author_inventory_blake3: String,
    pub m5ps_snapshot: String,
    pub m4ce_snapshot: String,
    pub published_abc_blake3: String,
    pub loaded_abc_blake3: String,
    pub m5ps_checks_executed: i64,
    pub m4ce_checks_executed: u64,
    pub published_generations: u64,
    pub enqueued_events: u64,
    pub pending_queue_len: usize,
    pub rejected_pre_enqueue: u64,
    pub rejected_in_flight: u64,
    pub inprocess_dispatches: u64,
    pub external_process_spawns_on_dispatch: u64,
    pub local_race_compiles: u64,
    pub live_instances: usize,
    pub active_call_leases: usize,
    pub active_views: usize,
    pub live_owned_bytes: usize,
}

/// Summary returned when `AgeM6Session::close` completes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgeM6CloseSummary {
    pub released_internal_hold: bool,
    pub closed_remote_session: bool,
    pub live_instances_after_close: usize,
    pub active_call_leases_after_close: usize,
    pub pending_queue_cleared: usize,
}

// ---------------------------------------------------------------------------
// Independent M4CE/1 verification & admission context (used by live flow + V-02)
// ---------------------------------------------------------------------------

/// Expected provenance context for a single `M4CE/1` check request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct M6ExpectedM4ceRequest {
    pub request_id: String,
    pub package: String,
    pub entry: String,
    pub component: String,
    pub probe_instance: String,
    pub config_id: String,
    pub body_generation: u64,
    pub modules: Vec<AgeM6Module>,
    pub expected_identity: CheckedIdentity,
    pub expected_m4ce_snapshot: String,
    pub author_inventory_blake3: String,
}

impl M6ExpectedM4ceRequest {
    pub fn build(
        request_id: impl Into<String>,
        package: impl Into<String>,
        entry: impl Into<String>,
        component: impl Into<String>,
        probe_instance: impl Into<String>,
        config_id: impl Into<String>,
        body_generation: u64,
        modules: Vec<AgeM6Module>,
        expected_identity: CheckedIdentity,
    ) -> Result<Self, AgeM6Error> {
        let gen_i64 = i64::try_from(body_generation).map_err(|_| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.generation-overflow",
                "body_generation outside i64",
            )
        })?;
        let expected_m4ce_snapshot = compute_m4ce_snapshot_digest(&modules, gen_i64);
        let author_inventory_blake3 = compute_author_inventory_digest(&modules);
        Ok(Self {
            request_id: request_id.into(),
            package: package.into(),
            entry: entry.into(),
            component: component.into(),
            probe_instance: probe_instance.into(),
            config_id: config_id.into(),
            body_generation,
            modules,
            expected_identity,
            expected_m4ce_snapshot,
            author_inventory_blake3,
        })
    }

    pub fn to_request_json(&self) -> Value {
        let gen_i64 = self.body_generation as i64;
        let files: Vec<Value> = self
            .modules
            .iter()
            .map(|m| {
                json!({
                    "name": m.file_name,
                    "version": m.version,
                    "epoch": gen_i64,
                    "content": m.content,
                })
            })
            .collect();
        json!({
            "protocol": M4CE_PROTOCOL,
            "request_id": self.request_id,
            "package": self.package,
            "entry": self.entry,
            "component": self.component,
            "instance": self.probe_instance,
            "module_generation": gen_i64,
            "files": files,
            "expected": {
                "compiler": self.expected_identity.compiler,
                "package": self.expected_identity.package,
                "checker": M4CE_CHECKER,
            },
        })
    }
}

/// Verified and admitted candidate ready for atomic instance installation.
pub struct VerifiedM6Candidate {
    pub request_id: String,
    pub body_generation: u64,
    pub m4ce_snapshot: String,
    pub published_abc_blake3: String,
    pub checked_component: CheckedComponent,
    pub handlers: BTreeMap<String, AgeM6HandlerInfo>,
    pub unit: AdmittedServiceUnit,
}

fn json_non_empty_str<'a>(obj: &'a Value, key: &str) -> Result<&'a str, AgeM6Error> {
    obj.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-partial-echo",
                format!("M4CE/1 response missing or empty `{key}`"),
            )
        })
}

fn parse_json_range(value: &Value, context: &str) -> Result<(usize, usize), AgeM6Error> {
    let arr = value
        .get("range")
        .and_then(Value::as_array)
        .filter(|a| a.len() == 2)
        .ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-partial-echo",
                format!("M4CE/1 {context} missing valid range"),
            )
        })?;
    let a = arr[0]
        .as_i64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-partial-echo",
                format!("M4CE/1 {context} invalid range start"),
            )
        })?;
    let b = arr[1]
        .as_i64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-partial-echo",
                format!("M4CE/1 {context} invalid range end"),
            )
        })?;
    if b < a {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-partial-echo",
            format!("M4CE/1 {context} inverted range {a}..{b}"),
        ));
    }
    Ok((a, b))
}

fn project_m4ce_non_ok_diagnostic(response: &Value) -> Option<ServiceDiagnosticEnvelope> {
    let status = response.get("status").and_then(Value::as_str)?;
    let code = response
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let stage = response
        .get("stage")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let message = response
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("M4CE/1 refusal");
    let diag = response.get("diagnostic");
    let located = diag
        .and_then(|d| d.get("located"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let span = if located {
        diag.and_then(|d| d.get("range"))
            .and_then(Value::as_array)
            .filter(|a| a.len() == 2)
            .and_then(|a| Some((a[0].as_u64()?, a[1].as_u64()?)))
            .map(|(start, end)| ByteSpan { start, end })
    } else {
        None
    };
    let file_id = diag
        .and_then(|d| d.get("module"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let is_semantic = status == "rejected"
        && matches!(
            stage,
            "domain" | "bind" | "typecheck" | "event" | "parse" | "syntax"
        );
    let (terminal, publish_intent, diagnostics, error_code, error_message) = if is_semantic {
        (
            ServiceTerminalKind::SourceDiagnostic,
            PublishIntent::PublishDiagnostics,
            vec![ServiceDiagItem {
                stage: stage.to_string(),
                code: code.to_string(),
                message: message.to_string(),
                span,
                file_id,
                decl_kind: None,
                decl_span: None,
                slice: None,
                surface_fact: None,
            }],
            None,
            None,
        )
    } else {
        let terminal = match status {
            "stale" => ServiceTerminalKind::Stale,
            "rejected" => ServiceTerminalKind::AuthorizationDenied,
            _ => ServiceTerminalKind::TransportFailure,
        };
        (
            terminal,
            PublishIntent::RetainLastGood,
            Vec::new(),
            Some(code.to_string()),
            Some(message.to_string()),
        )
    };
    Some(ServiceDiagnosticEnvelope {
        schema: SERVICE_DIAGNOSTIC_SCHEMA.to_string(),
        version: SERVICE_DIAGNOSTIC_VERSION,
        source: ServiceDiagSource::M4CheckedEvents,
        source_protocol: M4CE_PROTOCOL.to_string(),
        operation: "check".to_string(),
        terminal,
        publish_intent,
        correlation: RequestCorrelation {
            request_id: response
                .get("request_id")
                .and_then(Value::as_str)
                .map(str::to_string),
            snapshot: response
                .get("snapshot")
                .and_then(Value::as_str)
                .map(str::to_string),
            generation: response.get("module_generation").and_then(Value::as_u64),
            component_or_instance: match (
                response.get("component").and_then(Value::as_str),
                response.get("instance").and_then(Value::as_str),
            ) {
                (Some(c), Some(i)) => Some(format!("{c}/{i}")),
                _ => None,
            },
            ..Default::default()
        },
        diagnostics,
        raw_status: Some(status.to_string()),
        raw_rc: None,
        error_code,
        error_message,
    })
}

/// Strictly verify an `M4CE/1` JSON response against `expected`, verify every
/// echoed file (name, inventory, version, epoch, byte length), recompute and
/// compare the `M4CE/1` snapshot digest, verify publisher identity, require a
/// real `publication.status == "ok"` ABC payload, and admit it through
/// `InProcessServiceHost::admit_artifact` (PLAN-1476).
pub fn verify_and_admit_m4ce_response(
    host: &InProcessServiceHost,
    expected: &M6ExpectedM4ceRequest,
    response: &Value,
) -> Result<VerifiedM6Candidate, AgeM6Error> {
    let status = response
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("missing");
    if status != "ok" {
        let code = response
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        let stage = response
            .get("stage")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        let msg = response
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("M4CE/1 check refused");
        let mut err = AgeM6Error::new(
            AgeM6RejectStage::Verification,
            format!("age.m6.m4ce-{status}.{code}"),
            format!("M4CE/1 {status} ({stage}/{code}): {msg}"),
        );
        if let Some(env) = project_m4ce_non_ok_diagnostic(response) {
            err = err.with_diagnostics(env);
        }
        return Err(err);
    }

    // 1. Strict protocol / request / component / instance / generation echo check.
    if json_non_empty_str(response, "protocol")? != M4CE_PROTOCOL {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-protocol-mismatch",
            "M4CE/1 protocol mismatch",
        ));
    }
    let got_req = json_non_empty_str(response, "request_id")?;
    if got_req != expected.request_id {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-request-mismatch",
            format!(
                "M4CE/1 response request_id `{got_req}` != expected `{}`",
                expected.request_id
            ),
        ));
    }
    let got_pkg = json_non_empty_str(response, "package")?;
    if got_pkg != expected.package {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-package-mismatch",
            format!(
                "M4CE/1 response package `{got_pkg}` != expected `{}`",
                expected.package
            ),
        ));
    }
    let got_entry = json_non_empty_str(response, "entry")?;
    if got_entry != expected.entry {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-entry-mismatch",
            format!(
                "M4CE/1 response entry `{got_entry}` != expected `{}`",
                expected.entry
            ),
        ));
    }
    let got_comp = json_non_empty_str(response, "component")?;
    if got_comp != expected.component {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-component-mismatch",
            format!(
                "M4CE/1 response component `{got_comp}` != expected `{}`",
                expected.component
            ),
        ));
    }
    let got_inst = json_non_empty_str(response, "instance")?;
    if got_inst != expected.probe_instance {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-instance-mismatch",
            format!(
                "M4CE/1 response instance `{got_inst}` != expected `{}`",
                expected.probe_instance
            ),
        ));
    }
    let got_gen = response
        .get("module_generation")
        .and_then(Value::as_i64)
        .ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-partial-echo",
                "M4CE/1 response missing module_generation",
            )
        })?;
    if got_gen != expected.body_generation as i64 {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-generation-mismatch",
            format!(
                "M4CE/1 response module_generation {got_gen} != expected {}",
                expected.body_generation
            ),
        ));
    }

    // 2. Publisher identity check (compiler, package, checker).
    let identity_obj = response.get("identity").ok_or_else(|| {
        AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-partial-echo",
            "M4CE/1 response missing identity object",
        )
    })?;
    let got_compiler = json_non_empty_str(identity_obj, "compiler")?;
    let got_id_pkg = json_non_empty_str(identity_obj, "package")?;
    let got_checker = json_non_empty_str(identity_obj, "checker")?;
    if got_compiler != expected.expected_identity.compiler
        || got_id_pkg != expected.expected_identity.package
        || got_checker != M4CE_CHECKER
    {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-identity-mismatch",
            format!(
                "M4CE/1 response identity mismatch (compiler={got_compiler}, package={got_id_pkg}, checker={got_checker})"
            ),
        ));
    }

    // 3. Full file inventory echo check: count, name, inventory, version, epoch, byte length.
    let files_arr = response
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-partial-echo",
                "M4CE/1 response missing files array",
            )
        })?;
    if files_arr.len() != expected.modules.len() {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-files-mismatch",
            format!(
                "M4CE/1 response file count {} != expected {}",
                files_arr.len(),
                expected.modules.len()
            ),
        ));
    }
    for (row, module) in files_arr.iter().zip(expected.modules.iter()) {
        let name = json_non_empty_str(row, "name")?;
        let inventory = json_non_empty_str(row, "inventory")?;
        let version = row.get("version").and_then(Value::as_i64).ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-partial-echo",
                format!("M4CE/1 file `{name}` missing version"),
            )
        })?;
        let epoch = row.get("epoch").and_then(Value::as_i64).ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-partial-echo",
                format!("M4CE/1 file `{name}` missing epoch"),
            )
        })?;
        let bytes = row.get("bytes").and_then(Value::as_i64).ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-partial-echo",
                format!("M4CE/1 file `{name}` missing bytes"),
            )
        })?;
        if name != module.file_name
            || inventory != module.id
            || version != module.version
            || epoch != expected.body_generation as i64
            || bytes != module.content.len() as i64
        {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-file-version-or-bytes-mismatch",
                format!(
                    "M4CE/1 file mismatch: got ({name}, inv={inventory}, ver={version}, epoch={epoch}, bytes={bytes}) != expected ({}, inv={}, ver={}, epoch={}, bytes={})",
                    module.file_name,
                    module.id,
                    module.version,
                    expected.body_generation,
                    module.content.len()
                ),
            ));
        }
    }

    // 4. Independent M4CE/1 snapshot BLAKE3 verification (catches same-length byte swaps!).
    let got_snapshot = json_non_empty_str(response, "snapshot")?;
    if !is_hex64(got_snapshot) || got_snapshot != expected.expected_m4ce_snapshot {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-snapshot-mismatch",
            format!(
                "M4CE/1 snapshot digest `{got_snapshot}` != recomputed `{}`",
                expected.expected_m4ce_snapshot
            ),
        ));
    }

    // 5. Parse checked component messages & handlers (reject partial echoes).
    let result_obj = response.get("result").ok_or_else(|| {
        AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-partial-echo",
            "M4CE/1 response missing result object",
        )
    })?;
    if json_non_empty_str(result_obj, "component")? != expected.component {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-component-mismatch",
            "M4CE/1 result.component differs from requested component",
        ));
    }
    let messages_arr = result_obj
        .get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-partial-echo",
                "M4CE/1 result missing messages array",
            )
        })?;
    let mut messages = Vec::with_capacity(messages_arr.len());
    for m in messages_arr {
        let slots_arr = m.get("slots").and_then(Value::as_array).ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-partial-echo",
                "M4CE/1 message missing slots array",
            )
        })?;
        let mut slots = Vec::with_capacity(slots_arr.len());
        for s in slots_arr {
            slots.push(CheckedSlot {
                type_name: json_non_empty_str(s, "type")?.to_string(),
                module: json_non_empty_str(s, "module")?.to_string(),
                range: parse_json_range(s, "slot")?,
            });
        }
        messages.push(CheckedMessage {
            name: json_non_empty_str(m, "name")?.to_string(),
            module: json_non_empty_str(m, "module")?.to_string(),
            range: parse_json_range(m, "message")?,
            slots,
        });
    }

    let handlers_arr = result_obj
        .get("handlers")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-partial-echo",
                "M4CE/1 result missing handlers array",
            )
        })?;
    let mut handler_names = Vec::with_capacity(handlers_arr.len());
    let mut handler_map = BTreeMap::new();
    let mut m4ce_handler_inputs = Vec::with_capacity(handlers_arr.len());
    for h in handlers_arr {
        let msg = json_non_empty_str(h, "msg")?.to_string();
        let row = h.get("row").and_then(Value::as_i64).ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-partial-echo",
                format!("M4CE/1 handler `{msg}` missing row"),
            )
        })?;
        let params_arr = h
            .get("params")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut param_types = Vec::with_capacity(params_arr.len());
        let mut unsupported_reason = None;
        for p in &params_arr {
            let ty = json_non_empty_str(p, "type")?.to_string();
            if !matches!(ty.as_str(), "int" | "i32" | "bool") && unsupported_reason.is_none() {
                unsupported_reason = Some(format!(
                    "handler `{msg}` parameter type `{ty}` is not supported by M6 AGE scalar event dispatch"
                ));
            }
            param_types.push(ty);
        }
        let runtime_supported = unsupported_reason.is_none();
        handler_names.push(msg.clone());
        m4ce_handler_inputs.push(M4ceHandlerInput {
            msg: msg.clone(),
            row,
            param_types: param_types.clone(),
        });
        handler_map.insert(
            msg.clone(),
            AgeM6HandlerInfo {
                msg,
                row,
                export_def_id: format!("d{row}"),
                param_types,
                runtime_supported,
                unsupported_reason,
            },
        );
    }

    // 6. Require executable published ABC (reject check-only / missing / failed publication).
    let publication = response.get("publication").ok_or_else(|| {
        AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.publication-missing",
            "M4CE/1 response carries no publication payload (check-only cannot execute)",
        )
    })?;
    if publication.get("status").and_then(Value::as_str) != Some("ok") {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.publication-not-ok",
            format!(
                "M4CE/1 publication status is {:?} (missing executable ABC): {}",
                publication.get("status").and_then(Value::as_str),
                publication
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("no executable ABC")
            ),
        ));
    }

    // 7. Convert into neutral PLAN-1476 PublishedServiceArtifact + TrustedServiceExpectation
    //    and admit through InProcessServiceHost::admit_artifact (verifies ABC decode,
    //    owner scope, exports, globals, inits, unit re-verification, dry-link).
    let publisher = PublisherIdentity {
        publisher_id: M4CE_CHECKER.to_string(),
        compiler_digest: expected.expected_identity.compiler.clone(),
        package_digest: expected.expected_identity.package.clone(),
        checker_id: M4CE_CHECKER.to_string(),
    };
    let module_owner = format!("{}::{}", expected.package, expected.component);
    let (artifact, expectation) = artifact_from_m4ce_publication(
        publisher,
        &expected.expected_m4ce_snapshot,
        &expected.config_id,
        &expected.request_id,
        expected.body_generation,
        module_owner,
        publication,
        &m4ce_handler_inputs,
    )
    .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Verification, e.code, e.to_string()))?;

    let published_abc_blake3 = expectation.expected_abc_blake3.clone().ok_or_else(|| {
        AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.abc-digest-missing",
            "published artifact missing expected_abc_blake3",
        )
    })?;

    let unit = host
        .admit_artifact(&artifact, &expectation)
        .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Verification, e.code, e.to_string()))?;

    if unit.abc_blake3() != published_abc_blake3 {
        return Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.abc-digest-mismatch",
            format!(
                "loaded ABC digest `{}` != published `{published_abc_blake3}`",
                unit.abc_blake3()
            ),
        ));
    }

    Ok(VerifiedM6Candidate {
        request_id: expected.request_id.clone(),
        body_generation: expected.body_generation,
        m4ce_snapshot: expected.expected_m4ce_snapshot.clone(),
        published_abc_blake3,
        checked_component: CheckedComponent {
            name: expected.component.clone(),
            messages,
            handlers: handler_names,
        },
        handlers: handler_map,
        unit,
    })
}

// ---------------------------------------------------------------------------
// Live AgeM6Session (persistent M5PS/1 + M4CE/1 + InProcessServiceHost + 1478)
// ---------------------------------------------------------------------------

struct LiveAgeInstance {
    ticket: InstanceTicket,
    dispatch_ticket: AgeM6DispatchTicket,
    dispatch_count: u64,
}

/// Explicit M6 AGE session backed by:
/// * PLAN-1475 persistent `M5PS/1` `ServiceSessionClient` + `SessionHandle` + `ResultHold`
/// * Real `M4CE/1` checked-event + published ABC producer
/// * PLAN-1476 `InProcessServiceHost` executing verified ABC in-process
/// * PLAN-1478 host-owned `HostAuthorityRegistry` & `ServiceExecPermit`
pub struct AgeM6Session {
    pid: u64,
    config: M6AgeProducerConfig,
    session_owner: String,
    package: String,
    entry: String,
    component: String,
    modules: Vec<AgeM6Module>,
    m5ps_client: Option<ServiceSessionClient>,
    m5ps_session: Option<SessionHandle>,
    active_hold: Option<ResultHold>,
    inprocess: InProcessServiceHost,
    open_gen: u64,
    body_generation: u64,
    next_request_seq: u64,
    next_queue_id: u64,
    author_inventory_blake3: String,
    active_m5ps_snapshot: String,
    active_m4ce_snapshot: String,
    published_abc_blake3: String,
    loaded_abc_blake3: String,
    active_checked: CheckedComponent,
    active_handlers: BTreeMap<String, AgeM6HandlerInfo>,
    active_unit: AdmittedServiceUnit,
    instances: BTreeMap<String, LiveAgeInstance>,
    queue: VecDeque<QueuedAgeEvent>,
    m5ps_checks_executed: i64,
    m4ce_checks_executed: u64,
    published_generations: u64,
    enqueued_events: u64,
    rejected_pre_enqueue: u64,
    rejected_in_flight: u64,
    last_diagnostics: Option<ServiceDiagnosticEnvelope>,
    m4ce_state_dir: PathBuf,
    closed: bool,
}

impl AgeM6Session {
    /// Open an explicit M6 AGE session for a single-module (`main`) source.
    pub fn open(
        config: M6AgeProducerConfig,
        session_owner: impl Into<String>,
        component: impl Into<String>,
        source: &str,
        instance_ids: &[&str],
    ) -> Result<Self, AgeM6Error> {
        let modules = vec![AgeM6Module::new("main", 1, 1, source)];
        Self::open_modules(
            config,
            session_owner,
            component,
            modules,
            "main",
            instance_ids,
        )
    }

    /// Open an explicit M6 AGE session for a full module inventory.
    pub fn open_modules(
        config: M6AgeProducerConfig,
        session_owner: impl Into<String>,
        component: impl Into<String>,
        modules: Vec<AgeM6Module>,
        entry: impl Into<String>,
        instance_ids: &[&str],
    ) -> Result<Self, AgeM6Error> {
        let session_owner = session_owner.into();
        let component = component.into();
        let entry = entry.into();
        if session_owner.trim().is_empty() || component.trim().is_empty() {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Preparation,
                "age.m6.invalid-argument",
                "session_owner and component must be non-empty",
            ));
        }
        if instance_ids.is_empty() {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Preparation,
                "age.m6.no-instances",
                "at least one instance_id is required",
            ));
        }
        validate_module_inventory(&modules, &entry)?;

        let pid = NEXT_M6_PID.fetch_add(1, Ordering::Relaxed);
        let m5ps_snap_root = config.snap_root.join(format!("m6-s{pid}-m5ps"));
        let m4ce_state_dir = config.snap_root.join(format!("m6-s{pid}-m4ce"));
        std::fs::create_dir_all(&m5ps_snap_root).map_err(|e| {
            AgeM6Error::new(
                AgeM6RejectStage::Preparation,
                "age.m6.state-dir",
                format!("create {}: {e}", m5ps_snap_root.display()),
            )
        })?;
        std::fs::create_dir_all(&m4ce_state_dir).map_err(|e| {
            AgeM6Error::new(
                AgeM6RejectStage::Preparation,
                "age.m6.state-dir",
                format!("create {}: {e}", m4ce_state_dir.display()),
            )
        })?;

        let sess_cfg = ServiceSessionConfig::new(
            &config.m5ps_tool,
            config.m5ps_frontend.clone(),
            &m5ps_snap_root,
        )
        .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Preparation, e.code(), e.to_string()))?
        .with_impl_choice(config.impl_choice)
        .with_wire_impl_id(&config.wire_impl_id);

        let mut m5ps_client = ServiceSessionClient::spawn(sess_cfg)
            .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Preparation, e.code(), e.to_string()))?;
        let mut m5ps_session = m5ps_client.open_session(&session_owner).map_err(|e| {
            AgeM6Error::new(AgeM6RejectStage::Verification, e.code(), e.to_string())
        })?;

        let inprocess = InProcessServiceHost::new();
        let package = "app".to_string();
        let open_gen = 1u64;
        let body_generation = 1u64;
        let request_id = format!("age-m6-s{pid}-o{open_gen}-g{body_generation}-r1");

        // Step 1: Run real M5PS/1 check on full module inventory.
        let m5ps_pub = run_m5ps_clean_check(
            &mut m5ps_client,
            &mut m5ps_session,
            &request_id,
            &package,
            &entry,
            config.config_id(),
            &modules,
        )?;
        let active_m5ps_snapshot = m5ps_pub
            .reply
            .check
            .as_ref()
            .map(|c| c.snapshot.clone())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AgeM6Error::new(
                    AgeM6RejectStage::Verification,
                    "age.m6.m5ps-snapshot-missing",
                    "M5PS/1 clean publish lacked snapshot digest",
                )
            })?;
        let m5ps_checks_executed = m5ps_pub.executed_total;

        // Step 2: Acquire read-only M5PS/1 ResultHold (never grants execution permit!).
        let active_hold = m5ps_client.hold(&m5ps_session).map_err(|e| {
            AgeM6Error::new(AgeM6RejectStage::Verification, e.code(), e.to_string())
        })?;

        // Step 3: Run real M4CE/1 check & strictly verify/admit published ABC.
        let probe_instance = format!("s{pid}-o{open_gen}-g{body_generation}");
        let expected_m4ce = M6ExpectedM4ceRequest::build(
            &request_id,
            &package,
            &entry,
            &component,
            &probe_instance,
            config.config_id(),
            body_generation,
            modules.clone(),
            config.m4ce_identity.clone(),
        )?;
        let raw_response = run_m4ce_process(
            &config.m4ce_tool,
            &config.m4ce_gen1,
            &m4ce_state_dir,
            config.m4ce_timeout_ms,
            &expected_m4ce,
        )?;
        let candidate = verify_and_admit_m4ce_response(&inprocess, &expected_m4ce, &raw_response)?;

        // Step 4: Instantiate isolated instances in InProcessServiceHost.
        let connection_gen = m5ps_client.connection_gen();
        let mut instances = BTreeMap::new();
        for &inst_id in instance_ids {
            let inst_ticket = inprocess
                .instantiate(inst_id, &candidate.unit)
                .map_err(|e| {
                    AgeM6Error::new(AgeM6RejectStage::Verification, e.code, e.to_string())
                })?;
            let dispatch_ticket = AgeM6DispatchTicket {
                session_pid: pid,
                connection_gen,
                open_gen,
                body_generation,
                component: component.clone(),
                instance_id: inst_id.to_string(),
                instance_epoch: inst_ticket.instance_epoch(),
                m4ce_snapshot: candidate.m4ce_snapshot.clone(),
                abc_blake3: candidate.unit.abc_blake3().to_string(),
            };
            instances.insert(
                inst_id.to_string(),
                LiveAgeInstance {
                    ticket: inst_ticket,
                    dispatch_ticket,
                    dispatch_count: 0,
                },
            );
        }

        let loaded_abc_blake3 = candidate.unit.abc_blake3().to_string();
        Ok(Self {
            pid,
            config,
            session_owner,
            package,
            entry,
            component,
            modules,
            m5ps_client: Some(m5ps_client),
            m5ps_session: Some(m5ps_session),
            active_hold: Some(active_hold),
            inprocess,
            open_gen,
            body_generation,
            next_request_seq: 1,
            next_queue_id: 0,
            author_inventory_blake3: expected_m4ce.author_inventory_blake3,
            active_m5ps_snapshot,
            active_m4ce_snapshot: candidate.m4ce_snapshot,
            published_abc_blake3: candidate.published_abc_blake3,
            loaded_abc_blake3,
            active_checked: candidate.checked_component,
            active_handlers: candidate.handlers,
            active_unit: candidate.unit,
            instances,
            queue: VecDeque::new(),
            m5ps_checks_executed,
            m4ce_checks_executed: 1,
            published_generations: 1,
            enqueued_events: 0,
            rejected_pre_enqueue: 0,
            rejected_in_flight: 0,
            last_diagnostics: Some(m5ps_pub.envelope),
            m4ce_state_dir,
            closed: false,
        })
    }

    // ---- Inspection & provenance accessors ----

    pub fn event_backend(&self) -> &'static str {
        M6_EVENT_BACKEND
    }

    pub fn pid(&self) -> u64 {
        self.pid
    }

    fn client(&self) -> Result<&ServiceSessionClient, AgeM6Error> {
        self.m5ps_client.as_ref().ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "M5PS/1 client has been shut down",
            )
        })
    }

    fn client_mut(&mut self) -> Result<&mut ServiceSessionClient, AgeM6Error> {
        self.m5ps_client.as_mut().ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "M5PS/1 client has been shut down",
            )
        })
    }

    pub fn connection_gen(&self) -> u64 {
        self.m5ps_client
            .as_ref()
            .map(ServiceSessionClient::connection_gen)
            .unwrap_or(0)
    }

    pub fn m5ps_drop_report(&self) -> Option<SessionDropReport> {
        self.m5ps_client
            .as_ref()
            .map(ServiceSessionClient::drop_report)
    }

    pub fn open_gen(&self) -> u64 {
        self.open_gen
    }

    pub fn body_generation(&self) -> u64 {
        self.body_generation
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    pub fn component_name(&self) -> &str {
        &self.component
    }

    pub fn modules(&self) -> &[AgeM6Module] {
        &self.modules
    }

    pub fn author_inventory_blake3(&self) -> &str {
        &self.author_inventory_blake3
    }

    pub fn active_m5ps_snapshot(&self) -> &str {
        &self.active_m5ps_snapshot
    }

    pub fn active_m4ce_snapshot(&self) -> &str {
        &self.active_m4ce_snapshot
    }

    pub fn published_abc_blake3(&self) -> &str {
        &self.published_abc_blake3
    }

    pub fn loaded_abc_blake3(&self) -> &str {
        &self.loaded_abc_blake3
    }

    pub fn checked_component(&self) -> &CheckedComponent {
        &self.active_checked
    }

    pub fn handler_info(&self, msg: &str) -> Option<&AgeM6HandlerInfo> {
        self.active_handlers.get(msg)
    }

    pub fn last_diagnostics(&self) -> Option<&ServiceDiagnosticEnvelope> {
        self.last_diagnostics.as_ref()
    }

    pub fn invalidation(&self) -> Result<ConnectionInvalidation, AgeM6Error> {
        Ok(self.client()?.invalidation())
    }

    /// Read-only `SessionIdentity` from the active PLAN-1475 `SessionHandle`.
    /// Hosts use this with `HostAuthorityRegistry::grant(PermitGrantRequest::for_session(...))`
    /// to mint execution permits explicitly outside this session.
    pub fn session_identity(&self) -> Result<SessionIdentity, AgeM6Error> {
        let handle = self.m5ps_session.as_ref().ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "session has no active M5PS/1 handle",
            )
        })?;
        Ok(handle.identity())
    }

    /// Build a read-only `PermitGrantRequest` descriptor for `instance_id`.
    ///
    /// NOTE: This does NOT mint a permit; the caller/host MUST pass it to its
    /// own `HostAuthorityRegistry::grant(...)`.
    pub fn permit_grant_request(
        &self,
        instance_id: &str,
    ) -> Result<PermitGrantRequest, AgeM6Error> {
        if self.closed {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "cannot build permit request for a closed session",
            ));
        }
        if !self.instances.contains_key(instance_id) {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::PreEnqueue,
                "age.m6.instance-unknown",
                format!("unknown instance `{instance_id}`"),
            ));
        }
        let identity = self.session_identity()?;
        Ok(PermitGrantRequest::for_session(
            &identity,
            PermitOperation::AgeDispatch,
            self.open_gen,
            instance_id,
            self.active_m4ce_snapshot.clone(),
            self.body_generation,
        ))
    }

    /// Current generation- and epoch-bound dispatch ticket for `instance_id`.
    pub fn dispatch_ticket(&self, instance_id: &str) -> Result<AgeM6DispatchTicket, AgeM6Error> {
        if self.closed {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "session is closed",
            ));
        }
        self.instances
            .get(instance_id)
            .map(|inst| inst.dispatch_ticket.clone())
            .ok_or_else(|| {
                AgeM6Error::new(
                    AgeM6RejectStage::PreEnqueue,
                    "age.m6.instance-unknown",
                    format!("unknown instance `{instance_id}`"),
                )
            })
    }

    pub fn instance_ids(&self) -> Vec<String> {
        self.instances.keys().cloned().collect()
    }

    pub fn instance_dispatch_count(&self, instance_id: &str) -> u64 {
        self.instances
            .get(instance_id)
            .map(|i| i.dispatch_count)
            .unwrap_or(0)
    }

    pub fn inprocess_instance_dispatch_count(&self, instance_id: &str) -> u64 {
        self.inprocess.instance_dispatch_count(instance_id)
    }

    pub fn inprocess_metrics(&self) -> InProcessServiceMetrics {
        self.inprocess.metrics()
    }

    pub fn metrics(&self) -> AgeM6SessionMetrics {
        let ip = self.inprocess.metrics();
        AgeM6SessionMetrics {
            backend: M6_EVENT_BACKEND,
            session_pid: self.pid,
            connection_gen: self.connection_gen(),
            open_gen: self.open_gen,
            body_generation: self.body_generation,
            component: self.component.clone(),
            author_inventory_blake3: self.author_inventory_blake3.clone(),
            m5ps_snapshot: self.active_m5ps_snapshot.clone(),
            m4ce_snapshot: self.active_m4ce_snapshot.clone(),
            published_abc_blake3: self.published_abc_blake3.clone(),
            loaded_abc_blake3: self.loaded_abc_blake3.clone(),
            m5ps_checks_executed: self.m5ps_checks_executed,
            m4ce_checks_executed: self.m4ce_checks_executed,
            published_generations: self.published_generations,
            enqueued_events: self.enqueued_events,
            pending_queue_len: self.queue.len(),
            rejected_pre_enqueue: self.rejected_pre_enqueue,
            rejected_in_flight: self.rejected_in_flight,
            inprocess_dispatches: ip.inprocess_dispatches,
            external_process_spawns_on_dispatch: ip.external_process_spawns,
            local_race_compiles: 0,
            live_instances: ip.live_instances,
            active_call_leases: ip.active_call_leases,
            active_views: ip.active_views,
            live_owned_bytes: ip.live_owned_bytes,
        }
    }

    /// Mint an explicit read-only `ResultHold` on the current published M5PS/1
    /// result. Holding a result NEVER grants execution authority.
    pub fn hold_published_result(&mut self) -> Result<ResultHold, AgeM6Error> {
        if self.closed {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "cannot hold result on a closed session",
            ));
        }
        let handle = self.m5ps_session.as_ref().ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "no active M5PS/1 session handle",
            )
        })?;
        let client = self.m5ps_client.as_mut().ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "M5PS/1 client has been shut down",
            )
        })?;
        client
            .hold(handle)
            .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Lifecycle, e.code(), e.to_string()))
    }

    /// Read a historical held result via its opaque `ResultHold`.
    pub fn read_hold(
        &mut self,
        hold: &ResultHold,
    ) -> Result<ServiceDiagnosticEnvelope, AgeM6Error> {
        self.client_mut()?
            .read_hold(hold)
            .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Lifecycle, e.code(), e.to_string()))
    }

    /// Query live server-side `M5PS/1` resource counters (`sessions/results/holds/refs`).
    pub fn m5ps_stats(&mut self) -> Result<SessionStats, AgeM6Error> {
        self.client_mut()?
            .stats()
            .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Lifecycle, e.code(), e.to_string()))
    }

    /// Pure read-only observation of an instance's global slots via PLAN-1476.
    pub fn observe_globals(&self, instance_id: &str) -> Result<Vec<ServiceValue>, AgeM6Error> {
        if self.closed {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "cannot observe globals on a closed session",
            ));
        }
        let inst = self.instances.get(instance_id).ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::PreEnqueue,
                "age.m6.instance-unknown",
                format!("unknown instance `{instance_id}`"),
            )
        })?;
        self.inprocess
            .read_globals(&inst.ticket)
            .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Lifecycle, e.code, e.to_string()))
    }

    /// Pure read-only observation of an instance's `i32` model slots.
    pub fn observe_i32(&self, instance_id: &str) -> Result<Vec<i32>, AgeM6Error> {
        let vals = self.observe_globals(instance_id)?;
        service_values_to_i32s(vals)
    }

    // ---- Instance creation / reuse within current admitted generation ----

    /// Create a new isolated instance from the already-admitted current ABC unit
    /// (zero external processes, zero local compiles).
    pub fn add_instance(&mut self, instance_id: &str) -> Result<AgeM6DispatchTicket, AgeM6Error> {
        if self.closed {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "cannot add instance on a closed session",
            ));
        }
        let inst_ticket = self
            .inprocess
            .instantiate(instance_id, &self.active_unit)
            .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Lifecycle, e.code, e.to_string()))?;
        let dispatch_ticket = AgeM6DispatchTicket {
            session_pid: self.pid,
            connection_gen: self.connection_gen(),
            open_gen: self.open_gen,
            body_generation: self.body_generation,
            component: self.component.clone(),
            instance_id: instance_id.to_string(),
            instance_epoch: inst_ticket.instance_epoch(),
            m4ce_snapshot: self.active_m4ce_snapshot.clone(),
            abc_blake3: self.loaded_abc_blake3.clone(),
        };
        self.instances.insert(
            instance_id.to_string(),
            LiveAgeInstance {
                ticket: inst_ticket,
                dispatch_ticket: dispatch_ticket.clone(),
                dispatch_count: 0,
            },
        );
        Ok(dispatch_ticket)
    }

    /// Destroy an instance and recreate it under the same name with a brand-new
    /// `instance_epoch` (invalidating all prior tickets for `instance_id`).
    pub fn recreate_instance(
        &mut self,
        instance_id: &str,
    ) -> Result<AgeM6DispatchTicket, AgeM6Error> {
        if self.closed {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "cannot recreate instance on a closed session",
            ));
        }
        let inst_ticket = self
            .inprocess
            .replace_instance(instance_id, &self.active_unit)
            .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Lifecycle, e.code, e.to_string()))?;
        let dispatch_ticket = AgeM6DispatchTicket {
            session_pid: self.pid,
            connection_gen: self.connection_gen(),
            open_gen: self.open_gen,
            body_generation: self.body_generation,
            component: self.component.clone(),
            instance_id: instance_id.to_string(),
            instance_epoch: inst_ticket.instance_epoch(),
            m4ce_snapshot: self.active_m4ce_snapshot.clone(),
            abc_blake3: self.loaded_abc_blake3.clone(),
        };
        self.instances.insert(
            instance_id.to_string(),
            LiveAgeInstance {
                ticket: inst_ticket,
                dispatch_ticket: dispatch_ticket.clone(),
                dispatch_count: 0,
            },
        );
        Ok(dispatch_ticket)
    }

    // ---- Phase 1: Pre-enqueue gate (message, types, arity, target, ticket) ----

    /// Validate a parameterized event BEFORE enqueuing it.
    ///
    /// Rejects closed sessions, cross-session/stale tickets, unknown targets,
    /// unknown messages, missing handlers, unsupported runtime message types,
    /// arity mismatches, type mismatches, and out-of-range ints with **0**
    /// events enqueued and **0** dispatches.
    pub fn enqueue_event(
        &mut self,
        ticket: &AgeM6DispatchTicket,
        msg: &str,
        args: &[AgeM6Arg],
    ) -> Result<u64, AgeM6Error> {
        if let Err(err) = self.validate_pre_enqueue(ticket, msg, args) {
            self.rejected_pre_enqueue += 1;
            return Err(err);
        }
        self.next_queue_id += 1;
        let queue_id = self.next_queue_id;
        self.enqueued_events += 1;
        self.queue.push_back(QueuedAgeEvent {
            queue_id,
            ticket: ticket.clone(),
            msg: msg.to_string(),
            args: args.to_vec(),
        });
        Ok(queue_id)
    }

    /// Validate and enqueue a supported zero-arg (unit) message, enforcing the
    /// exact same ticket, receiver, message, and handler checks.
    pub fn enqueue_unit_event(
        &mut self,
        ticket: &AgeM6DispatchTicket,
        msg: &str,
    ) -> Result<u64, AgeM6Error> {
        self.enqueue_event(ticket, msg, &[])
    }

    fn validate_pre_enqueue(
        &self,
        ticket: &AgeM6DispatchTicket,
        msg: &str,
        args: &[AgeM6Arg],
    ) -> Result<(), AgeM6Error> {
        if self.closed {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::PreEnqueue,
                "age.m6.session-closed",
                "session is closed; event refused before enqueue",
            ));
        }
        if ticket.session_pid != self.pid {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::PreEnqueue,
                "age.m6.dispatch-other-session",
                format!(
                    "ticket belongs to session pid {}, current is {}",
                    ticket.session_pid, self.pid
                ),
            ));
        }
        let current_conn = self.connection_gen();
        if ticket.connection_gen != current_conn {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::PreEnqueue,
                "age.m6.dispatch-stale-connection",
                format!(
                    "ticket connection_gen {} != active {}",
                    ticket.connection_gen, current_conn
                ),
            ));
        }
        if ticket.open_gen != self.open_gen || ticket.body_generation != self.body_generation {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::PreEnqueue,
                "age.m6.dispatch-stale-generation",
                format!(
                    "ticket (open_gen={}, body_gen={}) != active (open_gen={}, body_gen={})",
                    ticket.open_gen, ticket.body_generation, self.open_gen, self.body_generation
                ),
            ));
        }
        if ticket.component != self.component {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::PreEnqueue,
                "age.m6.target-component-mismatch",
                format!(
                    "ticket component `{}` != active `{}`",
                    ticket.component, self.component
                ),
            ));
        }
        let inst = self.instances.get(&ticket.instance_id).ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::PreEnqueue,
                "age.m6.instance-unknown",
                format!("unknown target instance `{}`", ticket.instance_id),
            )
        })?;
        if ticket.instance_epoch != inst.ticket.instance_epoch()
            || ticket.m4ce_snapshot != self.active_m4ce_snapshot
            || ticket.abc_blake3 != self.loaded_abc_blake3
        {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::PreEnqueue,
                "age.m6.dispatch-stale-instance",
                format!(
                    "ticket for `{}` (epoch={}) is stale against active epoch={}",
                    ticket.instance_id,
                    ticket.instance_epoch,
                    inst.ticket.instance_epoch()
                ),
            ));
        }

        // Message declaration check against checked component facts.
        let declared_msg = self
            .active_checked
            .messages
            .iter()
            .find(|m| m.name == msg)
            .ok_or_else(|| {
                let declared: Vec<&str> = self
                    .active_checked
                    .messages
                    .iter()
                    .map(|m| m.name.as_str())
                    .collect();
                let code = if self.active_handlers.contains_key(msg) {
                    "age.m6.message-unsupported-lifecycle"
                } else {
                    "age.m6.message-unknown"
                };
                AgeM6Error::new(
                    AgeM6RejectStage::PreEnqueue,
                    code,
                    format!(
                        "message `{msg}` is not a declared event of `{}` (declared: {})",
                        self.component,
                        declared.join(", ")
                    ),
                )
            })?;

        let handler = self.active_handlers.get(msg).ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::PreEnqueue,
                "age.m6.handler-missing",
                format!(
                    "message `{msg}` @{}[{}..{}] has no checked handler",
                    declared_msg.module, declared_msg.range.0, declared_msg.range.1
                ),
            )
        })?;

        if args.len() != declared_msg.slots.len() {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::PreEnqueue,
                "age.m6.arity-mismatch",
                format!(
                    "`{msg}` expects {} arg(s), got {} @{}[{}..{}]",
                    declared_msg.slots.len(),
                    args.len(),
                    declared_msg.module,
                    declared_msg.range.0,
                    declared_msg.range.1
                ),
            ));
        }

        for (idx, (arg, slot)) in args.iter().zip(declared_msg.slots.iter()).enumerate() {
            if arg.lane_name() != slot.type_name {
                return Err(AgeM6Error::new(
                    AgeM6RejectStage::PreEnqueue,
                    "age.m6.type-mismatch",
                    format!(
                        "`{msg}` slot {idx} declares `{}`, got `{}` @{}[{}..{}]",
                        slot.type_name,
                        arg.lane_name(),
                        slot.module,
                        slot.range.0,
                        slot.range.1
                    ),
                ));
            }
            if let AgeM6Arg::Int64(n) = arg {
                if i32::try_from(*n).is_err() {
                    return Err(AgeM6Error::new(
                        AgeM6RejectStage::PreEnqueue,
                        "age.m6.int-out-of-range",
                        format!(
                            "`{msg}` slot {idx} integer {n} outside i32 range @{}[{}..{}]",
                            slot.module, slot.range.0, slot.range.1
                        ),
                    ));
                }
            }
        }

        if !handler.runtime_supported {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::PreEnqueue,
                "age.m6.message-unsupported-runtime-arg",
                handler
                    .unsupported_reason
                    .clone()
                    .unwrap_or_else(|| format!("message `{msg}` is not supported at runtime")),
            ));
        }

        Ok(())
    }

    // ---- Phase 2: Dequeue + live PLAN-1478 permit + PLAN-1476 in-process dispatch ----

    /// Dequeue the next queued event and execute it in-process through
    /// `InProcessServiceHost::dispatch`, re-verifying session liveness, ticket,
    /// current generation, instance epoch, and the host-issued PLAN-1478
    /// `ServiceExecPermit` BEFORE dispatch and BEFORE commit.
    pub fn dispatch_next(
        &mut self,
        registry: &HostAuthorityRegistry,
        permit: &ServiceExecPermit,
    ) -> Result<AgeM6DispatchRecord, AgeM6Error> {
        if self.closed {
            self.rejected_in_flight += 1;
            return Err(AgeM6Error::new(
                AgeM6RejectStage::InFlight,
                "age.m6.session-closed",
                "session closed; late dispatch rejected with 0 executions and 0 commits",
            ));
        }
        let Some(event) = self.queue.pop_front() else {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::InFlight,
                "age.m6.queue-empty",
                "no queued event to dispatch",
            ));
        };
        match self.execute_queued_event(registry, permit, &event) {
            Ok(rec) => Ok(rec),
            Err(err) => {
                self.rejected_in_flight += 1;
                Err(err)
            }
        }
    }

    /// Convenience synchronous helper: run pre-enqueue gate (`enqueue_event`),
    /// then immediately dequeue and execute with the caller's PLAN-1478 permit.
    pub fn dispatch_event(
        &mut self,
        registry: &HostAuthorityRegistry,
        permit: &ServiceExecPermit,
        ticket: &AgeM6DispatchTicket,
        msg: &str,
        args: &[AgeM6Arg],
    ) -> Result<AgeM6DispatchRecord, AgeM6Error> {
        let _queue_id = self.enqueue_event(ticket, msg, args)?;
        self.dispatch_next(registry, permit)
    }

    /// Convenience synchronous helper for supported zero-arg messages (checks
    /// ticket at pre-enqueue AND permit at dequeue/dispatch).
    pub fn dispatch_unit_event(
        &mut self,
        registry: &HostAuthorityRegistry,
        permit: &ServiceExecPermit,
        ticket: &AgeM6DispatchTicket,
        msg: &str,
    ) -> Result<AgeM6DispatchRecord, AgeM6Error> {
        self.dispatch_event(registry, permit, ticket, msg, &[])
    }

    fn execute_queued_event(
        &mut self,
        registry: &HostAuthorityRegistry,
        permit: &ServiceExecPermit,
        event: &QueuedAgeEvent,
    ) -> Result<AgeM6DispatchRecord, AgeM6Error> {
        if self.closed {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::InFlight,
                "age.m6.session-closed",
                "session closed before dequeue; event dropped with 0 commits",
            ));
        }
        let session_identity = self
            .session_identity()
            .map_err(|e| AgeM6Error::new(AgeM6RejectStage::InFlight, e.code, e.message))?;
        let current_conn = self.connection_gen();
        if !session_identity.invalidation.is_valid() {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::InFlight,
                "authority.connection-invalidated",
                format!(
                    "connection {} is invalidated ({})",
                    current_conn,
                    session_identity
                        .invalidation
                        .invalidation_reason()
                        .unwrap_or_else(|| "disconnected".into())
                ),
            ));
        }

        // Re-verify ticket against live connection, generation, snapshot, ABC & instance epoch.
        if event.ticket.session_pid != self.pid
            || event.ticket.connection_gen != current_conn
            || event.ticket.open_gen != self.open_gen
            || event.ticket.body_generation != self.body_generation
            || event.ticket.m4ce_snapshot != self.active_m4ce_snapshot
            || event.ticket.abc_blake3 != self.loaded_abc_blake3
        {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::InFlight,
                "age.m6.in-flight-stale-generation",
                format!(
                    "queued event #{} ticket (conn={}, open={}, gen={}) is stale against active (conn={}, open={}, gen={})",
                    event.queue_id,
                    event.ticket.connection_gen,
                    event.ticket.open_gen,
                    event.ticket.body_generation,
                    current_conn,
                    self.open_gen,
                    self.body_generation
                ),
            ));
        }

        // Reject non-AgeDispatch permits (including CompileTimeEval!) explicitly before dispatch.
        if permit.scope().operation != PermitOperation::AgeDispatch {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::InFlight,
                "authority.operation-mismatch",
                format!(
                    "AGE event dispatch requires `{}`, got `{}`",
                    PermitOperation::AgeDispatch,
                    permit.scope().operation
                ),
            ));
        }

        let handler = self
            .active_handlers
            .get(&event.msg)
            .cloned()
            .ok_or_else(|| {
                AgeM6Error::new(
                    AgeM6RejectStage::InFlight,
                    "age.m6.handler-missing",
                    format!("handler `{}` missing at dequeue", event.msg),
                )
            })?;

        let service_args: Vec<ServiceArg<'_>> = event
            .args
            .iter()
            .map(|a| match a {
                AgeM6Arg::Int(n) => Ok(ServiceArg::I32(*n)),
                AgeM6Arg::Int64(n) => i32::try_from(*n).map(ServiceArg::I32).map_err(|_| {
                    AgeM6Error::new(
                        AgeM6RejectStage::InFlight,
                        "age.m6.int-out-of-range",
                        format!("integer {n} outside i32 range"),
                    )
                }),
                AgeM6Arg::Bool(b) => Ok(ServiceArg::Bool(*b)),
                other => Err(AgeM6Error::new(
                    AgeM6RejectStage::InFlight,
                    "age.m6.message-unsupported-runtime-arg",
                    format!("unsupported runtime arg lane `{}`", other.lane_name()),
                )),
            })
            .collect::<Result<_, _>>()?;

        let target = PermitVerifyTarget {
            holder: session_identity.owner.clone(),
            operation: PermitOperation::AgeDispatch,
            impl_choice: session_identity.impl_choice,
            connection_gen: session_identity.connection_gen,
            session_id: format!("{}:{}", session_identity.owner, session_identity.wire_token),
            open_gen: self.open_gen,
            instance_id: event.ticket.instance_id.clone(),
            source_snapshot_hash: self.active_m4ce_snapshot.clone(),
            published_result_gen: self.body_generation,
            candidate_artifact_digest: None,
        };

        let inst = self
            .instances
            .get_mut(&event.ticket.instance_id)
            .ok_or_else(|| {
                AgeM6Error::new(
                    AgeM6RejectStage::InFlight,
                    "age.m6.instance-unknown",
                    format!("instance `{}` missing at dequeue", event.ticket.instance_id),
                )
            })?;
        if inst.ticket.instance_epoch() != event.ticket.instance_epoch {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::InFlight,
                "age.m6.in-flight-stale-instance",
                format!(
                    "instance `{}` epoch changed ({} != {}) before dequeue",
                    event.ticket.instance_id,
                    event.ticket.instance_epoch,
                    inst.ticket.instance_epoch()
                ),
            ));
        }

        let outcome = self
            .inprocess
            .dispatch(
                registry,
                permit,
                &target,
                &inst.ticket,
                &event.msg,
                &service_args,
                ResultTransferPolicy::BorrowOnly,
                &DispatchBudget::default(),
            )
            .map_err(|e| AgeM6Error::new(AgeM6RejectStage::InFlight, e.code, e.to_string()))?;

        inst.dispatch_count += 1;
        let globals_i32 = service_values_to_i32s(outcome.globals_snapshot.clone())?;
        Ok(AgeM6DispatchRecord {
            instance_id: event.ticket.instance_id.clone(),
            component: self.component.clone(),
            msg: event.msg.clone(),
            export_def_id: handler.export_def_id,
            abc_blake3: inst.ticket.abc_blake3().to_string(),
            body_generation: self.body_generation,
            av_execution_seq: outcome.av_execution_seq,
            steps: outcome.steps,
            globals_i32,
            globals: outcome.globals_snapshot,
        })
    }

    // ---- Atomic candidate update & generation swap (AC-03 / V-03) ----

    /// Update a single module by `id` (e.g. `"main"`).
    ///
    /// * Runs real `M5PS/1` check -> publishes diagnostics if source is bad while
    ///   preserving the live old generation & instances untouched!
    /// * Runs real `M4CE/1` check -> verifies every file/version/epoch/snapshot/
    ///   identity/ABC digest -> admits candidate in `InProcessServiceHost`.
    /// * Atomically swaps all managed instances ONLY after candidate verification
    ///   & init succeed, returning fresh tickets for the new generation.
    pub fn update_module(
        &mut self,
        module_id: &str,
        new_content: &str,
    ) -> Result<BTreeMap<String, AgeM6DispatchTicket>, AgeM6Error> {
        if self.closed {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "cannot update a closed session",
            ));
        }
        let mut next_modules = self.modules.clone();
        let Some(target) = next_modules.iter_mut().find(|m| m.id == module_id) else {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.module-unknown",
                format!("unknown module `{module_id}`"),
            ));
        };
        target.version += 1;
        target.content = new_content.to_string();
        self.update_modules(next_modules)
    }

    /// Update the full module inventory atomically.
    pub fn update_modules(
        &mut self,
        next_modules: Vec<AgeM6Module>,
    ) -> Result<BTreeMap<String, AgeM6DispatchTicket>, AgeM6Error> {
        if self.closed {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "cannot update a closed session",
            ));
        }
        validate_module_inventory(&next_modules, &self.entry)?;
        let candidate_gen = self.body_generation + 1;
        self.next_request_seq += 1;
        let request_id = format!(
            "age-m6-s{}-o{}-g{}-r{}",
            self.pid, self.open_gen, candidate_gen, self.next_request_seq
        );

        let m5ps_client = self.m5ps_client.as_mut().ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "M5PS/1 client has been shut down",
            )
        })?;
        let m5ps_session = self.m5ps_session.as_mut().ok_or_else(|| {
            AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "no active M5PS/1 handle",
            )
        })?;

        // Step 1: Real M5PS/1 check on candidate modules.
        // If bad source produces diagnostics, record `last_diagnostics` and return
        // error WITHOUT touching any live instance or active generation!
        let m5ps_pub = match run_m5ps_clean_check(
            m5ps_client,
            m5ps_session,
            &request_id,
            &self.package,
            &self.entry,
            self.config.config_id(),
            &next_modules,
        ) {
            Ok(pub_ok) => pub_ok,
            Err(err) => {
                if let Some(ref env) = err.diagnostics {
                    self.last_diagnostics = Some(env.clone());
                }
                return Err(err);
            }
        };
        self.m5ps_checks_executed = m5ps_pub.executed_total;
        let next_m5ps_snapshot = m5ps_pub
            .reply
            .check
            .as_ref()
            .map(|c| c.snapshot.clone())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AgeM6Error::new(
                    AgeM6RejectStage::Verification,
                    "age.m6.m5ps-snapshot-missing",
                    "M5PS/1 clean publish lacked snapshot digest",
                )
            })?;

        // Step 2: Real M4CE/1 check + strict verification + PLAN-1476 admission.
        let probe_instance = format!("s{}-o{}-g{}", self.pid, self.open_gen, candidate_gen);
        let expected_m4ce = M6ExpectedM4ceRequest::build(
            &request_id,
            &self.package,
            &self.entry,
            &self.component,
            &probe_instance,
            self.config.config_id(),
            candidate_gen,
            next_modules.clone(),
            self.config.m4ce_identity.clone(),
        )?;
        let raw_response = run_m4ce_process(
            &self.config.m4ce_tool,
            &self.config.m4ce_gen1,
            &self.m4ce_state_dir,
            self.config.m4ce_timeout_ms,
            &expected_m4ce,
        )?;
        self.m4ce_checks_executed += 1;
        let candidate =
            match verify_and_admit_m4ce_response(&self.inprocess, &expected_m4ce, &raw_response) {
                Ok(c) => c,
                Err(err) => {
                    if let Some(ref env) = err.diagnostics {
                        self.last_diagnostics = Some(env.clone());
                    }
                    return Err(err);
                }
            };

        // Step 3: Mint fresh M5PS/1 hold BEFORE replacing old hold, then swap instances atomically.
        let next_hold = {
            let client_ref = self.m5ps_client.as_mut().expect("active client");
            let session_ref = self.m5ps_session.as_ref().expect("active handle");
            client_ref.hold(session_ref).map_err(|e| {
                AgeM6Error::new(AgeM6RejectStage::Verification, e.code(), e.to_string())
            })?
        };
        let old_hold = self.active_hold.replace(next_hold);
        if let Some(h) = old_hold {
            let _ = h.release();
        }

        let tickets = self.install_admitted_candidate(
            next_modules,
            expected_m4ce.author_inventory_blake3,
            next_m5ps_snapshot,
            candidate,
            m5ps_pub.envelope,
        )?;
        Ok(tickets)
    }

    /// Build the exact expected `M6ExpectedM4ceRequest` for a hypothetical next
    /// candidate generation (and run `m4-checked-events` if desired) so callers
    /// can test strict payload verification against tampered/stale/check-only
    /// `M4CE/1` JSON payloads without touching live instances on failure!
    pub fn probe_raw_m4ce_for_modules(
        &mut self,
        modules: Vec<AgeM6Module>,
        candidate_gen: u64,
        request_id: &str,
        probe_instance: &str,
    ) -> Result<(M6ExpectedM4ceRequest, Value), AgeM6Error> {
        let expected = M6ExpectedM4ceRequest::build(
            request_id,
            &self.package,
            &self.entry,
            &self.component,
            probe_instance,
            self.config.config_id(),
            candidate_gen,
            modules,
            self.config.m4ce_identity.clone(),
        )?;
        // Use a temporary private state dir so probing does not advance the
        // session's accepted M4CE generation counter.
        let probe_state = self
            .m4ce_state_dir
            .join(format!("probe-{}", self.next_request_seq + 1000));
        let raw = run_m4ce_process(
            &self.config.m4ce_tool,
            &self.config.m4ce_gen1,
            &probe_state,
            self.config.m4ce_timeout_ms,
            &expected,
        )?;
        let _ = std::fs::remove_dir_all(&probe_state);
        Ok((expected, raw))
    }

    /// Attempt to verify and adopt an externally supplied `M4CE/1` response JSON
    /// against `expected`. On ANY verification failure (same-length byte swap,
    /// wrong version/digest, wrong instance, missing ABC, valid old payload from
    /// another request, partial echo), rejects cleanly and leaves ALL live
    /// instances and state 100% untouched.
    pub fn verify_and_reject_or_admit_m4ce_json(
        &self,
        expected: &M6ExpectedM4ceRequest,
        response: &Value,
    ) -> Result<VerifiedM6Candidate, AgeM6Error> {
        verify_and_admit_m4ce_response(&self.inprocess, expected, response)
    }

    fn install_admitted_candidate(
        &mut self,
        next_modules: Vec<AgeM6Module>,
        author_inventory_blake3: String,
        next_m5ps_snapshot: String,
        candidate: VerifiedM6Candidate,
        envelope: ServiceDiagnosticEnvelope,
    ) -> Result<BTreeMap<String, AgeM6DispatchTicket>, AgeM6Error> {
        let connection_gen = self.connection_gen();
        let existing_ids: Vec<String> = self.instances.keys().cloned().collect();
        let mut next_instances = BTreeMap::new();
        let mut new_tickets = BTreeMap::new();

        for inst_id in &existing_ids {
            let inst_ticket = self
                .inprocess
                .replace_instance(inst_id, &candidate.unit)
                .map_err(|e| {
                    AgeM6Error::new(AgeM6RejectStage::Verification, e.code, e.to_string())
                })?;
            let dispatch_ticket = AgeM6DispatchTicket {
                session_pid: self.pid,
                connection_gen,
                open_gen: self.open_gen,
                body_generation: candidate.body_generation,
                component: self.component.clone(),
                instance_id: inst_id.clone(),
                instance_epoch: inst_ticket.instance_epoch(),
                m4ce_snapshot: candidate.m4ce_snapshot.clone(),
                abc_blake3: candidate.unit.abc_blake3().to_string(),
            };
            new_tickets.insert(inst_id.clone(), dispatch_ticket.clone());
            next_instances.insert(
                inst_id.clone(),
                LiveAgeInstance {
                    ticket: inst_ticket,
                    dispatch_ticket,
                    dispatch_count: 0,
                },
            );
        }

        self.modules = next_modules;
        self.body_generation = candidate.body_generation;
        self.author_inventory_blake3 = author_inventory_blake3;
        self.active_m5ps_snapshot = next_m5ps_snapshot;
        self.active_m4ce_snapshot = candidate.m4ce_snapshot;
        self.published_abc_blake3 = candidate.published_abc_blake3;
        self.loaded_abc_blake3 = candidate.unit.abc_blake3().to_string();
        self.active_checked = candidate.checked_component;
        self.active_handlers = candidate.handlers;
        self.active_unit = candidate.unit;
        self.instances = next_instances;
        self.published_generations += 1;
        self.last_diagnostics = Some(envelope);
        Ok(new_tickets)
    }

    // ---- Disconnect / reconnect & lifecycle teardown (AC-03 / V-03) ----

    /// Reap the current `M5PS/1` service connection (immediately invalidating
    /// its `ConnectionInvalidation`, all old PLAN-1478 permits bound to it, and
    /// all old tickets/holds), reconnect to a brand-new `M5PS/1` process with a
    /// strictly greater `connection_gen`, re-open the session, re-verify the
    /// current module inventory, and recreate all instances under their same
    /// names with fresh epochs.
    pub fn reconnect(&mut self) -> Result<BTreeMap<String, AgeM6DispatchTicket>, AgeM6Error> {
        if self.closed {
            return Err(AgeM6Error::new(
                AgeM6RejectStage::Lifecycle,
                "age.m6.session-closed",
                "cannot reconnect a closed session",
            ));
        }
        // Reconnect invalidates the old ConnectionInvalidation & reaps old child!
        let _new_conn = self
            .client_mut()?
            .reconnect()
            .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Lifecycle, e.code(), e.to_string()))?;
        // Drop old handle & hold from the invalidated connection.
        let _ = self.active_hold.take();
        let _ = self.m5ps_session.take();

        let owner = self.session_owner.clone();
        let mut fresh_session = self
            .client_mut()?
            .open_session(&owner)
            .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Lifecycle, e.code(), e.to_string()))?;
        self.open_gen += 1;
        for m in &mut self.modules {
            m.open_epoch += 1;
        }
        let next_gen = self.body_generation + 1;
        self.next_request_seq += 1;
        let request_id = format!(
            "age-m6-s{}-o{}-g{}-r{}",
            self.pid, self.open_gen, next_gen, self.next_request_seq
        );

        let (m5ps_pub, next_hold) = {
            let client = self.m5ps_client.as_mut().expect("active client");
            let pub_ok = run_m5ps_clean_check(
                client,
                &mut fresh_session,
                &request_id,
                &self.package,
                &self.entry,
                self.config.config_id(),
                &self.modules,
            )?;
            let hold = client.hold(&fresh_session).map_err(|e| {
                AgeM6Error::new(AgeM6RejectStage::Verification, e.code(), e.to_string())
            })?;
            (pub_ok, hold)
        };
        self.m5ps_checks_executed = m5ps_pub.executed_total;
        let next_m5ps_snapshot = m5ps_pub
            .reply
            .check
            .as_ref()
            .map(|c| c.snapshot.clone())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AgeM6Error::new(
                    AgeM6RejectStage::Verification,
                    "age.m6.m5ps-snapshot-missing",
                    "M5PS/1 clean publish after reconnect lacked snapshot digest",
                )
            })?;

        let probe_instance = format!("s{}-o{}-g{}", self.pid, self.open_gen, next_gen);
        let expected_m4ce = M6ExpectedM4ceRequest::build(
            &request_id,
            &self.package,
            &self.entry,
            &self.component,
            &probe_instance,
            self.config.config_id(),
            next_gen,
            self.modules.clone(),
            self.config.m4ce_identity.clone(),
        )?;
        let raw_response = run_m4ce_process(
            &self.config.m4ce_tool,
            &self.config.m4ce_gen1,
            &self.m4ce_state_dir,
            self.config.m4ce_timeout_ms,
            &expected_m4ce,
        )?;
        self.m4ce_checks_executed += 1;
        let candidate =
            verify_and_admit_m4ce_response(&self.inprocess, &expected_m4ce, &raw_response)?;

        self.m5ps_session = Some(fresh_session);
        self.active_hold = Some(next_hold);
        let next_modules = self.modules.clone();
        self.install_admitted_candidate(
            next_modules,
            expected_m4ce.author_inventory_blake3,
            next_m5ps_snapshot,
            candidate,
            m5ps_pub.envelope,
        )
    }

    /// Close the AGE session in strict teardown order:
    /// 1. Mark closed (immediately blocks new enqueues/dispatches/updates/holds).
    /// 2. Shut down `InProcessServiceHost` (reaps all instances; live_instances=0,
    ///    active_call_leases=0).
    /// 3. Release internal `ResultHold` once.
    /// 4. Close the remote `M5PS/1` `SessionHandle` once.
    ///
    /// External caller-owned `ResultHold`s remain readable until their own last
    /// release, after which `m5ps_stats()` reports all resource counters == 0.
    pub fn close(&mut self) -> Result<AgeM6CloseSummary, AgeM6Error> {
        if self.closed {
            let ip = self.inprocess.metrics();
            return Ok(AgeM6CloseSummary {
                released_internal_hold: false,
                closed_remote_session: false,
                live_instances_after_close: ip.live_instances,
                active_call_leases_after_close: ip.active_call_leases,
                pending_queue_cleared: 0,
            });
        }
        self.closed = true;
        let pending_queue_cleared = self.queue.len();
        self.queue.clear();

        self.inprocess
            .shutdown()
            .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Lifecycle, e.code, e.to_string()))?;
        self.instances.clear();

        let mut released_internal_hold = false;
        if let Some(hold) = self.active_hold.take() {
            match hold.release() {
                Ok(ReleaseOutcome::RemoteReleased { .. }) => released_internal_hold = true,
                Ok(ReleaseOutcome::LocalOwnerReleased { .. })
                | Ok(ReleaseOutcome::ConnectionUnreachable { .. }) => {}
                Err(e) => {
                    return Err(AgeM6Error::new(
                        AgeM6RejectStage::Lifecycle,
                        e.code(),
                        e.to_string(),
                    ));
                }
            }
        }

        let mut closed_remote_session = false;
        if let Some(mut handle) = self.m5ps_session.take() {
            if let Some(client) = self.m5ps_client.as_mut() {
                let _ = client.close_session(&mut handle).map_err(|e| {
                    AgeM6Error::new(AgeM6RejectStage::Lifecycle, e.code(), e.to_string())
                })?;
                closed_remote_session = true;
            }
        }

        let ip = self.inprocess.metrics();
        Ok(AgeM6CloseSummary {
            released_internal_hold,
            closed_remote_session,
            live_instances_after_close: ip.live_instances,
            active_call_leases_after_close: ip.active_call_leases,
            pending_queue_cleared,
        })
    }

    /// Gracefully shut down the underlying persistent `M5PS/1` process and
    /// return its full `SessionDropReport` (confirmed closes/releases, exit code).
    pub fn shutdown(mut self) -> Option<SessionDropReport> {
        if !self.closed {
            let _ = self.close();
        }
        let report = self.m5ps_client.take().map(ServiceSessionClient::shutdown);
        let _ = std::fs::remove_dir_all(&self.m4ce_state_dir);
        let m5ps_snap_dir = self.config.snap_root.join(format!("m6-s{}-m5ps", self.pid));
        let _ = std::fs::remove_dir_all(&m5ps_snap_dir);
        report
    }
}

impl Drop for AgeM6Session {
    fn drop(&mut self) {
        if !self.closed {
            let _ = self.close();
        }
        let _ = std::fs::remove_dir_all(&self.m4ce_state_dir);
    }
}

// Explicit entry points on `AgeSession` (keeps `AgeSession::open` and
// `AgeSession::open_checked` 100% untouched).
impl crate::AgeSession {
    /// PLAN-295: Open an explicit M6 AGE session backed by `M5PS/1`, `M4CE/1`
    /// published ABC, PLAN-1478 permits, and PLAN-1476 in-process execution.
    pub fn open_m6(
        config: M6AgeProducerConfig,
        session_owner: impl Into<String>,
        component: impl Into<String>,
        source: &str,
        instance_ids: &[&str],
    ) -> Result<AgeM6Session, AgeM6Error> {
        AgeM6Session::open(config, session_owner, component, source, instance_ids)
    }

    /// PLAN-295: Multi-module variant of [`Self::open_m6`].
    pub fn open_m6_modules(
        config: M6AgeProducerConfig,
        session_owner: impl Into<String>,
        component: impl Into<String>,
        modules: Vec<AgeM6Module>,
        entry: impl Into<String>,
        instance_ids: &[&str],
    ) -> Result<AgeM6Session, AgeM6Error> {
        AgeM6Session::open_modules(
            config,
            session_owner,
            component,
            modules,
            entry,
            instance_ids,
        )
    }
}

// ---------------------------------------------------------------------------
// Internal protocol runners (real M5PS/1 + real M4CE/1 subprocesses)
// ---------------------------------------------------------------------------

fn run_m5ps_clean_check(
    client: &mut ServiceSessionClient,
    session: &mut SessionHandle,
    request_id: &str,
    package: &str,
    entry: &str,
    config_id: &str,
    modules: &[AgeM6Module],
) -> Result<PublishableCheck, AgeM6Error> {
    let entry_file = if entry.ends_with(".at") {
        entry.to_string()
    } else {
        format!("{entry}.at")
    };
    let files: Vec<SessionSourceFile> = modules
        .iter()
        .map(|m| {
            SessionSourceFile::from_bytes(
                m.file_name.clone(),
                m.version,
                m.open_epoch,
                m.content.as_bytes().to_vec(),
            )
        })
        .collect();
    let snap = SessionProjectSnapshot::new(request_id, package, entry_file, config_id, files);
    let outcome = client
        .check(session, &snap)
        .map_err(|e| AgeM6Error::new(AgeM6RejectStage::Verification, e.code(), e.to_string()))?;
    match outcome {
        CheckOutcome::Published(pub_check) => {
            if pub_check.envelope.terminal == ServiceTerminalKind::Success
                && pub_check.envelope.publish_intent == PublishIntent::PublishCleanClear
            {
                Ok(pub_check)
            } else {
                let diag_count = pub_check.envelope.diagnostics.len();
                Err(AgeM6Error::new(
                    AgeM6RejectStage::Verification,
                    "age.m6.m5ps-source-diagnostics",
                    format!(
                        "M5PS/1 published {diag_count} diagnostic(s); candidate not executable"
                    ),
                )
                .with_diagnostics(pub_check.envelope))
            }
        }
        CheckOutcome::Refused(refusal) => Err(AgeM6Error::new(
            AgeM6RejectStage::Verification,
            format!("age.m6.m5ps-refused.rc{}", refusal.rc),
            format!(
                "M5PS/1 refused check (frame={} code={} rc={} terminal={:?})",
                refusal.frame_status, refusal.frame_code, refusal.rc, refusal.terminal
            ),
        )
        .with_diagnostics(refusal.envelope)),
    }
}

fn run_m4ce_process(
    tool: &Path,
    gen1: &Path,
    state_dir: &Path,
    timeout_ms: u64,
    expected: &M6ExpectedM4ceRequest,
) -> Result<Value, AgeM6Error> {
    std::fs::create_dir_all(state_dir).map_err(|e| {
        AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-state-dir",
            format!("create {}: {e}", state_dir.display()),
        )
    })?;
    let req_path = state_dir.join(format!("req-{}.json", expected.request_id));
    let req_json = expected.to_request_json();
    std::fs::write(&req_path, req_json.to_string()).map_err(|e| {
        AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-request-write",
            format!("write {}: {e}", req_path.display()),
        )
    })?;
    let output = Command::new(tool)
        .arg("check")
        .arg("--gen1")
        .arg(gen1)
        .arg("--request")
        .arg(&req_path)
        .arg("--state")
        .arg(state_dir)
        .arg("--timeout-ms")
        .arg(timeout_ms.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| {
            AgeM6Error::new(
                AgeM6RejectStage::Verification,
                "age.m6.m4ce-spawn-failed",
                format!("spawn `{}`: {e}", tool.display()),
            )
        })?;
    let _ = std::fs::remove_file(&req_path);
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    serde_json::from_slice::<Value>(&output.stdout).map_err(|e| {
        AgeM6Error::new(
            AgeM6RejectStage::Verification,
            "age.m6.m4ce-malformed-json",
            format!(
                "M4CE/1 output is not valid JSON ({e}); exit={:?}; stderr={stderr}",
                output.status.code()
            ),
        )
    })
}

fn service_values_to_i32s(values: Vec<ServiceValue>) -> Result<Vec<i32>, AgeM6Error> {
    values
        .into_iter()
        .map(|v| {
            v.as_i32().ok_or_else(|| {
                AgeM6Error::new(
                    AgeM6RejectStage::InFlight,
                    "age.m6.non-i32-global",
                    format!("unexpected non-i32 global value `{v:?}`"),
                )
            })
        })
        .collect()
}
