//! PLAN-294 (M6 B6): explicit, opt-in persistent `M5PS/1` project-check session
//! adapter for `auto-lsp`, reusing `auto_host_runtime::service_session`
//! (PLAN-1475) and `auto_host_runtime::service_diagnostic` (PLAN-1470).
//!
//! Architectural boundaries:
//! - Default RACE diagnostics, declaration index, completion, and existing
//!   single-shot `M4PC/1` (`AUTO_LSP_M4_PROJECT_CHECK_*`) remain intact.
//! - Selecting BOTH `AUTO_LSP_M4_PROJECT_CHECK_*` and
//!   `AUTO_LSP_M5_PROJECT_SESSION_*`, or giving incomplete/invalid M5 settings,
//!   reports a named configuration error, starts neither tool, and NEVER falls
//!   back to RACE or M4.
//! - Separate persistent connections are maintained per `(workspace_root,
//!   config, frontend_dir, frontend_identity)`.
//! - All blocking child-process I/O runs off async document locks.
//! - Before publishing LSP diagnostics, every result is verified for
//!   connection generation, invalidation liveness, implementation choice,
//!   session token, monotonic request seq, request id, full document set /
//!   versions / open epochs / content bytes, package, config, frontend
//!   identity, `auto.service-diagnostic/1` correlation, and `PublishIntent`.
//!   Only authorized results may publish or clear diagnostics; UTF-8 byte spans
//!   are converted to 0-based UTF-16 ranges from the exact held snapshot text.
//! - Result holds are minted on publish and old holds are explicitly released
//!   immediately upon replacement; shutdown explicitly releases holds, closes
//!   sessions, records final stats / drop reports, and removes private temp
//!   directories.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use auto_host_runtime::ace_impl::AceImplChoice;
use auto_host_runtime::service_diagnostic::{
    byte_span_to_utf16_range, validate_correlation, ExpectedCorrelation, PublishIntent,
    ServiceDiagnosticEnvelope, ServiceTerminalKind,
};
use auto_host_runtime::service_session::{
    is_hex64, CheckOutcome, ConnectionInvalidation, M5SessionReply, PendingCheck,
    PreparedM5psFrontend, PublishableCheck, ReleaseOutcome, ResultHold, ResultRef, ServiceRefusal,
    ServiceSessionClient, ServiceSessionConfig, ServiceSessionError, SessionDropReport,
    SessionHandle, SessionProjectSnapshot, SessionSourceFile, SessionStats,
};
use tower_lsp_server::ls_types::{Diagnostic, DiagnosticSeverity, NumberOrString, Position, Range};

use crate::diagnostics::DocumentSnapshot;
use crate::m4_project::{M4Config, M4Error, M4Selection, ProjectSnapshot};

pub const ENV_TOOL: &str = "AUTO_LSP_M5_PROJECT_SESSION_TOOL";
pub const ENV_FRONTEND: &str = "AUTO_LSP_M5_PROJECT_SESSION_FRONTEND";
pub const ENV_IDENTITY: &str = "AUTO_LSP_M5_PROJECT_SESSION_IDENTITY";
pub const ENV_CONFIG: &str = "AUTO_LSP_M5_PROJECT_SESSION_CONFIG";
pub const ENV_SNAP_ROOT: &str = "AUTO_LSP_M5_PROJECT_SESSION_SNAP_ROOT";
pub const ENV_TIMEOUT_MS: &str = "AUTO_LSP_M5_PROJECT_SESSION_TIMEOUT_MS";

pub const ENV_NAMES: [&str; 4] = [ENV_TOOL, ENV_FRONTEND, ENV_IDENTITY, ENV_CONFIG];

/// Aligned with M4's 15 s default check deadline (1..=30000 ms override).
pub const DEFAULT_CHECK_TIMEOUT: Duration = Duration::from_secs(15);
pub const MAX_CHECK_TIMEOUT_MS: u64 = 30_000;
pub const MAX_TOKEN_BYTES: usize = 64;

const DIAGNOSTIC_SOURCE: &str = "aace";
const EXPECTED_WIRE_IMPL: &str = "aace";

static SNAP_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

// ---------------------------------------------------------------------------
// Error model & explicit startup configuration
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct M5Error {
    pub code: String,
    pub message: String,
}

impl M5Error {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn from_m4_request_error(err: M4Error) -> Self {
        let code = if let Some(rest) = err.code.strip_prefix("m4.request/") {
            format!("m5.request/{rest}")
        } else {
            err.code
        };
        Self {
            code,
            message: err.message,
        }
    }
}

impl fmt::Display for M5Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.message.is_empty() {
            write!(f, "{}", self.code)
        } else {
            write!(f, "{}: {}", self.code, self.message)
        }
    }
}

impl std::error::Error for M5Error {}

fn is_token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_TOKEN_BYTES
        && s.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct M5Config {
    pub tool: PathBuf,
    pub frontend: PathBuf,
    pub expected_identity: String,
    pub config: String,
    pub snap_root: Option<PathBuf>,
    pub timeout: Duration,
}

#[derive(Debug, Clone)]
pub enum M5Selection {
    Disabled,
    Invalid(M5Error),
    Enabled(Arc<M5Config>),
}

impl M5Selection {
    pub fn from_env() -> Self {
        Self::from_lookup(|name| match std::env::var(name) {
            Ok(v) => Ok(Some(v)),
            Err(std::env::VarError::NotPresent) => Ok(None),
            Err(std::env::VarError::NotUnicode(_)) => Err(M5Error::new(
                "m5.config/invalid-env",
                format!("{name} is not valid UTF-8"),
            )),
        })
    }

    pub fn from_lookup<F>(lookup: F) -> Self
    where
        F: Fn(&str) -> Result<Option<String>, M5Error>,
    {
        match parse_env_selection(&lookup) {
            Ok(None) => M5Selection::Disabled,
            Ok(Some(config)) => M5Selection::Enabled(Arc::new(config)),
            Err(err) => M5Selection::Invalid(err),
        }
    }

    pub fn is_disabled(&self) -> bool {
        matches!(self, M5Selection::Disabled)
    }
}

fn parse_env_selection<F>(lookup: &F) -> Result<Option<M5Config>, M5Error>
where
    F: Fn(&str) -> Result<Option<String>, M5Error>,
{
    let tool = lookup(ENV_TOOL)?;
    let frontend = lookup(ENV_FRONTEND)?;
    let identity = lookup(ENV_IDENTITY)?;
    let config = lookup(ENV_CONFIG)?;
    let any = [&tool, &frontend, &identity, &config]
        .iter()
        .any(|value| value.is_some());
    if !any {
        return Ok(None);
    }

    let mut missing = Vec::new();
    if tool.as_deref().unwrap_or("").is_empty() {
        missing.push(ENV_TOOL);
    }
    if frontend.as_deref().unwrap_or("").is_empty() {
        missing.push(ENV_FRONTEND);
    }
    if identity.as_deref().unwrap_or("").is_empty() {
        missing.push(ENV_IDENTITY);
    }
    if config.as_deref().unwrap_or("").is_empty() {
        missing.push(ENV_CONFIG);
    }
    if !missing.is_empty() {
        return Err(M5Error::new(
            "m5.config/incomplete",
            format!(
                "explicit M5 session diagnostics selection is missing {}",
                missing.join(", ")
            ),
        ));
    }

    let snap_root = match lookup(ENV_SNAP_ROOT)? {
        Some(value) if value.is_empty() => {
            return Err(M5Error::new(
                "m5.config/invalid-snap-root",
                format!("{ENV_SNAP_ROOT} is set but empty"),
            ))
        }
        Some(value) => Some(PathBuf::from(value)),
        None => None,
    };

    let timeout = match lookup(ENV_TIMEOUT_MS)? {
        Some(value) if value.is_empty() => {
            return Err(M5Error::new(
                "m5.config/invalid-timeout",
                format!("{ENV_TIMEOUT_MS} is set but empty"),
            ))
        }
        Some(value) => {
            if value.len() > 6 || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(M5Error::new(
                    "m5.config/invalid-timeout",
                    format!("{ENV_TIMEOUT_MS} must be an integer number of milliseconds"),
                ));
            }
            let ms = value.parse::<u64>().map_err(|_| {
                M5Error::new(
                    "m5.config/invalid-timeout",
                    format!("{ENV_TIMEOUT_MS} must be an integer number of milliseconds"),
                )
            })?;
            if ms == 0 || ms > MAX_CHECK_TIMEOUT_MS {
                return Err(M5Error::new(
                    "m5.config/invalid-timeout",
                    format!("{ENV_TIMEOUT_MS} must be in 1..={MAX_CHECK_TIMEOUT_MS} ms"),
                ));
            }
            Duration::from_millis(ms)
        }
        None => DEFAULT_CHECK_TIMEOUT,
    };

    let tool = PathBuf::from(tool.unwrap_or_default());
    if !tool.is_absolute() {
        return Err(M5Error::new(
            "m5.config/invalid-tool-path",
            format!("{ENV_TOOL} must be an absolute path"),
        ));
    }
    let frontend = PathBuf::from(frontend.unwrap_or_default());
    if !frontend.is_absolute() {
        return Err(M5Error::new(
            "m5.config/invalid-frontend-path",
            format!("{ENV_FRONTEND} must be an absolute directory path"),
        ));
    }
    let expected_identity = identity.unwrap_or_default();
    if !is_hex64(&expected_identity) {
        return Err(M5Error::new(
            "m5.config/invalid-identity",
            format!("{ENV_IDENTITY} must be 64 lowercase hexadecimal characters"),
        ));
    }
    let config = config.unwrap_or_default();
    if !is_token(&config) {
        return Err(M5Error::new(
            "m5.config/invalid-config-key",
            format!("{ENV_CONFIG} must be a printable token up to {MAX_TOKEN_BYTES} bytes"),
        ));
    }
    if let Some(path) = &snap_root {
        if !path.is_absolute() {
            return Err(M5Error::new(
                "m5.config/invalid-snap-root",
                format!("{ENV_SNAP_ROOT} must be an absolute path"),
            ));
        }
    }

    Ok(Some(M5Config {
        tool,
        frontend,
        expected_identity,
        config,
        snap_root,
        timeout,
    }))
}

/// Unified diagnostics backend selection across Default RACE, M4 single-shot,
/// and M5 persistent session. Enforces mutual exclusion between M4 and M5.
#[derive(Debug, Clone)]
pub enum DiagnosticsSelection {
    DefaultRace,
    M4Enabled(Arc<M4Config>),
    M4Invalid(M4Error),
    M5Enabled(Arc<M5Config>),
    M5Invalid(M5Error),
    Conflict(M5Error),
}

impl DiagnosticsSelection {
    pub fn from_env() -> Self {
        Self::resolve(M4Selection::from_env(), M5Selection::from_env())
    }

    pub fn resolve(m4: M4Selection, m5: M5Selection) -> Self {
        match (m4, m5) {
            (M4Selection::Disabled, M5Selection::Disabled) => DiagnosticsSelection::DefaultRace,
            (M4Selection::Enabled(cfg), M5Selection::Disabled) => {
                DiagnosticsSelection::M4Enabled(cfg)
            }
            (M4Selection::Invalid(err), M5Selection::Disabled) => {
                DiagnosticsSelection::M4Invalid(err)
            }
            (M4Selection::Disabled, M5Selection::Enabled(cfg)) => {
                DiagnosticsSelection::M5Enabled(cfg)
            }
            (M4Selection::Disabled, M5Selection::Invalid(err)) => {
                DiagnosticsSelection::M5Invalid(err)
            }
            (_, _) => DiagnosticsSelection::Conflict(M5Error::new(
                "m5.config/conflict",
                "both AUTO_LSP_M4_PROJECT_CHECK_* and AUTO_LSP_M5_PROJECT_SESSION_* are configured; specify at most one explicit AACE backend",
            )),
        }
    }

    pub fn is_default_race(&self) -> bool {
        matches!(self, DiagnosticsSelection::DefaultRace)
    }

    pub fn is_m4(&self) -> bool {
        matches!(
            self,
            DiagnosticsSelection::M4Enabled(_) | DiagnosticsSelection::M4Invalid(_)
        )
    }

    pub fn is_m5_or_conflict(&self) -> bool {
        matches!(
            self,
            DiagnosticsSelection::M5Enabled(_)
                | DiagnosticsSelection::M5Invalid(_)
                | DiagnosticsSelection::Conflict(_)
        )
    }
}

impl M5Config {
    pub fn actual_frontend_identity(&self) -> Result<String, M5Error> {
        let identity_path = self.frontend.join("IDENTITY");
        let raw = std::fs::read_to_string(&identity_path).map_err(|e| {
            M5Error::new(
                "m5.config/frontend-missing",
                format!("cannot read {}: {e}", identity_path.display()),
            )
        })?;
        let actual = raw.trim();
        if !is_hex64(actual) {
            return Err(M5Error::new(
                "m5.config/frontend-identity-invalid",
                format!("{} is not a 64-character identity", identity_path.display()),
            ));
        }
        Ok(actual.to_string())
    }

    /// Runtime preflight: absolute existing tool, verified prepared M5PS
    /// frontend (`MANIFEST`, `IDENTITY`, `session-driver` digest, and matching
    /// config), plus externally recorded 64-hex identity.
    pub fn validate_runtime(&self) -> Result<PreparedM5psFrontend, M5Error> {
        let tool_meta = std::fs::metadata(&self.tool).map_err(|e| {
            M5Error::new(
                "m5.config/tool-missing",
                format!("{}: {e}", self.tool.display()),
            )
        })?;
        if !tool_meta.is_file() {
            return Err(M5Error::new(
                "m5.config/tool-missing",
                format!("{} is not a file", self.tool.display()),
            ));
        }
        let frontend_meta = std::fs::metadata(&self.frontend).map_err(|e| {
            M5Error::new(
                "m5.config/frontend-missing",
                format!("{}: {e}", self.frontend.display()),
            )
        })?;
        if !frontend_meta.is_dir() {
            return Err(M5Error::new(
                "m5.config/frontend-missing",
                format!("{} is not a directory", self.frontend.display()),
            ));
        }
        let prepared =
            PreparedM5psFrontend::load(&self.frontend, &self.config).map_err(|err| match err {
                ServiceSessionError::Preparation { code, message } => {
                    let mapped = match code {
                        "PREPARATION STALE" => "m5.config/frontend-config-mismatch",
                        "PREPARATION CORRUPT" => "m5.config/frontend-corrupt",
                        _ => "m5.config/frontend-missing",
                    };
                    M5Error::new(mapped, message)
                }
                other => M5Error::new("m5.config/frontend-invalid", other.to_string()),
            })?;
        if prepared.identity != self.expected_identity {
            return Err(M5Error::new(
                "m5.config/frontend-identity-mismatch",
                format!(
                    "recorded identity {} does not match {} ({})",
                    self.expected_identity,
                    self.frontend.join("IDENTITY").display(),
                    prepared.identity
                ),
            ));
        }
        Ok(prepared)
    }
}

// ---------------------------------------------------------------------------
// Snapshot conversion helpers
// ---------------------------------------------------------------------------

pub fn snapshot_from_documents(
    docs: &[DocumentSnapshot],
    root: Option<&Path>,
    entry_uri: &str,
    config: &str,
    frontend: &str,
) -> Result<ProjectSnapshot, M5Error> {
    ProjectSnapshot::from_documents(docs, root, entry_uri, config, frontend)
        .map_err(M5Error::from_m4_request_error)
}

pub fn to_session_snapshot(request_id: &str, snapshot: &ProjectSnapshot) -> SessionProjectSnapshot {
    let files = snapshot
        .docs
        .iter()
        .map(|doc| {
            SessionSourceFile::new(
                doc.name.clone(),
                doc.version,
                doc.epoch,
                doc.content.clone(),
            )
        })
        .collect();
    SessionProjectSnapshot::new(
        request_id,
        &snapshot.package,
        &snapshot.entry,
        &snapshot.config,
        files,
    )
}

// ---------------------------------------------------------------------------
// Connection separation, health state, hold management & lifecycle
// ---------------------------------------------------------------------------

/// Connections are separated per workspace root, config key, and prepared
/// frontend directory/identity.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ConnectionKey {
    pub workspace_root: PathBuf,
    pub config: String,
    pub frontend_dir: PathBuf,
    pub frontend_identity: String,
}

impl ConnectionKey {
    pub fn new(workspace_root: PathBuf, config: &M5Config) -> Self {
        Self {
            workspace_root,
            config: config.config.clone(),
            frontend_dir: config.frontend.clone(),
            frontend_identity: config.expected_identity.clone(),
        }
    }

    pub fn session_owner(&self, package: &str) -> String {
        let hash = blake3::hash(self.workspace_root.to_string_lossy().as_bytes())
            .to_hex()
            .to_string();
        format!("lsp-{package}-{}", &hash[..12])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceHealth {
    Responsive,
    Blocked {
        connection_gen: u64,
        op: String,
        timeout_ms: u64,
        reaped: bool,
    },
    Disconnected {
        connection_gen: u64,
        op: String,
        reaped: bool,
        detail: String,
    },
}

impl ServiceHealth {
    pub fn label(&self) -> &'static str {
        match self {
            ServiceHealth::Responsive => "responsive",
            ServiceHealth::Blocked { .. } => "blocked",
            ServiceHealth::Disconnected { .. } => "disconnected",
        }
    }

    pub fn is_responsive(&self) -> bool {
        matches!(self, ServiceHealth::Responsive)
    }
}

#[derive(Debug, Clone)]
pub struct ConnectionSummary {
    pub connection_gen: u64,
    pub session_token: i64,
    pub owner: String,
    pub reconnected_from: Option<u64>,
    pub invalidation: ConnectionInvalidation,
}

#[derive(Debug)]
pub struct SubmittedCheck {
    pub connection_gen: u64,
    pub session_token: i64,
    pub owner: String,
    pub seq: i64,
    pub request_id: String,
    pub reconnected_from: Option<u64>,
    pub invalidation: ConnectionInvalidation,
    pub pending: PendingCheck,
}

#[derive(Debug)]
pub struct CompletedCheck {
    pub connection_gen: u64,
    pub session_token: i64,
    pub owner: String,
    pub invalidation: ConnectionInvalidation,
    pub outcome: CheckOutcome,
    pub active_hold_token: Option<i64>,
    pub active_result_ref: Option<ResultRef>,
    pub released_previous_hold: Option<ReleaseOutcome>,
    pub stats: Option<SessionStats>,
}

#[derive(Debug, Clone)]
pub struct ShutdownSummary {
    pub key: ConnectionKey,
    pub had_responsive_health: bool,
    pub released_hold: Option<i64>,
    pub final_stats: Option<SessionStats>,
    pub drop_report: SessionDropReport,
    pub snap_dir_removed: bool,
}

#[derive(Debug, Clone)]
pub enum M5SessionCallError {
    Config(M5Error),
    Blocked {
        connection_gen: u64,
        op: String,
        timeout_ms: u64,
        reaped: bool,
    },
    Disconnected {
        connection_gen: u64,
        op: String,
        reaped: bool,
        detail: String,
    },
    FrameOrIdentity {
        code: String,
        message: String,
    },
    CorrelationMismatch {
        code: String,
        server_advanced: bool,
        message: String,
    },
    ServiceError {
        code: String,
        message: String,
    },
}

impl M5SessionCallError {
    pub fn code(&self) -> &str {
        match self {
            Self::Config(e) => e.code.as_str(),
            Self::Blocked { .. } => "m5.service/blocked",
            Self::Disconnected { .. } => "m5.service/disconnected",
            Self::FrameOrIdentity { code, .. }
            | Self::CorrelationMismatch { code, .. }
            | Self::ServiceError { code, .. } => code.as_str(),
        }
    }

    pub fn to_m5_error(&self) -> M5Error {
        match self {
            Self::Config(e) => e.clone(),
            Self::Blocked {
                connection_gen,
                op,
                timeout_ms,
                reaped,
            } => M5Error::new(
                "m5.service/blocked",
                format!(
                    "conn_gen={connection_gen} op={op} timed out after {timeout_ms}ms (reaped={reaped}); previous diagnostics kept"
                ),
            ),
            Self::Disconnected {
                connection_gen,
                op,
                reaped,
                detail,
            } => M5Error::new(
                "m5.service/disconnected",
                format!(
                    "conn_gen={connection_gen} op={op} disconnected (reaped={reaped}): {detail}; previous diagnostics kept"
                ),
            ),
            Self::FrameOrIdentity { code, message } => M5Error::new(code.clone(), message.clone()),
            Self::CorrelationMismatch {
                code,
                server_advanced,
                message,
            } => M5Error::new(
                format!("m5.correlation/{code}"),
                format!("{message} (server_advanced={server_advanced})"),
            ),
            Self::ServiceError { code, message } => M5Error::new(code.clone(), message.clone()),
        }
    }
}

struct ManagedConnection {
    client: ServiceSessionClient,
    session: SessionHandle,
    current_hold: Option<ResultHold>,
    health: ServiceHealth,
    snap_dir: PathBuf,
}

impl ManagedConnection {
    fn spawn(
        key: &ConnectionKey,
        package: &str,
        config: &M5Config,
        prepared: &PreparedM5psFrontend,
    ) -> Result<Self, M5SessionCallError> {
        let snap_base = config.snap_root.clone().unwrap_or_else(std::env::temp_dir);
        let seq = SNAP_DIR_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
        let snap_dir = snap_base.join(format!("auto-lsp-m5-{}-{seq}", std::process::id()));
        std::fs::create_dir_all(&snap_dir).map_err(|e| M5SessionCallError::ServiceError {
            code: "m5.snapshot/create-failed".into(),
            message: format!("create {}: {e}", snap_dir.display()),
        })?;

        let sess_cfg = ServiceSessionConfig::new(&config.tool, prepared.clone(), &snap_dir)
            .map_err(|e| {
                let _ = std::fs::remove_dir_all(&snap_dir);
                M5SessionCallError::Config(M5Error::new("m5.config/tool-invalid", e.to_string()))
            })?
            .with_impl_choice(AceImplChoice::Auto)
            .with_wire_impl_id(EXPECTED_WIRE_IMPL)
            .with_request_timeout(config.timeout);

        let mut client = ServiceSessionClient::spawn(sess_cfg).map_err(|e| {
            let _ = std::fs::remove_dir_all(&snap_dir);
            classify_client_error(0, "spawn", e)
        })?;
        let owner = key.session_owner(package);
        let session = match client.open_session(&owner) {
            Ok(session) => session,
            Err(e) => {
                let conn_gen = client.connection_gen();
                let _ = client.shutdown();
                let _ = std::fs::remove_dir_all(&snap_dir);
                return Err(classify_client_error(conn_gen, "open", e));
            }
        };
        Ok(Self {
            client,
            session,
            current_hold: None,
            health: ServiceHealth::Responsive,
            snap_dir,
        })
    }

    fn apply_error(&mut self, op: &str, err: ServiceSessionError) -> M5SessionCallError {
        let conn_gen = self.client.connection_gen();
        match err {
            ServiceSessionError::Timeout {
                connection_gen,
                op,
                timeout_ms,
                reaped,
            } => {
                self.health = ServiceHealth::Blocked {
                    connection_gen,
                    op: op.clone(),
                    timeout_ms,
                    reaped,
                };
                M5SessionCallError::Blocked {
                    connection_gen,
                    op,
                    timeout_ms,
                    reaped,
                }
            }
            ServiceSessionError::Disconnected {
                connection_gen,
                op,
                reaped,
                detail,
            } => {
                self.health = ServiceHealth::Disconnected {
                    connection_gen,
                    op: op.clone(),
                    reaped,
                    detail: detail.clone(),
                };
                M5SessionCallError::Disconnected {
                    connection_gen,
                    op,
                    reaped,
                    detail,
                }
            }
            ServiceSessionError::InvalidatedConnection {
                connection_gen,
                reason,
            } => {
                if self.health.is_responsive() {
                    self.health = ServiceHealth::Disconnected {
                        connection_gen,
                        op: op.to_string(),
                        reaped: true,
                        detail: reason.clone(),
                    };
                }
                M5SessionCallError::Disconnected {
                    connection_gen,
                    op: op.to_string(),
                    reaped: true,
                    detail: reason,
                }
            }
            ServiceSessionError::Frame { code, message } => {
                self.health = ServiceHealth::Disconnected {
                    connection_gen: conn_gen,
                    op: op.to_string(),
                    reaped: true,
                    detail: format!("{code}: {message}"),
                };
                M5SessionCallError::FrameOrIdentity {
                    code: format!("m5.frame/{code}"),
                    message,
                }
            }
            ServiceSessionError::IdentityMismatch { code, message } => {
                self.health = ServiceHealth::Disconnected {
                    connection_gen: conn_gen,
                    op: op.to_string(),
                    reaped: false,
                    detail: format!("{code}: {message}"),
                };
                M5SessionCallError::FrameOrIdentity {
                    code: format!("m5.identity/{code}"),
                    message,
                }
            }
            ServiceSessionError::Transport { code, message } => {
                self.health = ServiceHealth::Disconnected {
                    connection_gen: conn_gen,
                    op: op.to_string(),
                    reaped: true,
                    detail: format!("{code}: {message}"),
                };
                M5SessionCallError::Disconnected {
                    connection_gen: conn_gen,
                    op: op.to_string(),
                    reaped: true,
                    detail: format!("{code}: {message}"),
                }
            }
            ServiceSessionError::CorrelationMismatch {
                code,
                server_advanced,
                message,
            } => M5SessionCallError::CorrelationMismatch {
                code: code.to_string(),
                server_advanced,
                message,
            },
            other => M5SessionCallError::ServiceError {
                code: format!("m5.service/{}", other.code()),
                message: other.to_string(),
            },
        }
    }

    fn shutdown(mut self, key: ConnectionKey) -> ShutdownSummary {
        let had_responsive_health =
            self.health.is_responsive() && self.client.invalidation().is_valid();
        let mut released_hold = None;
        let mut final_stats = None;

        if had_responsive_health {
            if let Some(hold) = self.current_hold.take() {
                let token = hold.wire_hold_token();
                if let Ok(ReleaseOutcome::RemoteReleased { .. }) =
                    self.client.release_hold_for_session(&self.session, hold)
                {
                    released_hold = Some(token);
                }
            }
            let _ = self.client.close_session(&mut self.session);
            if let Ok(stats) = self.client.stats() {
                final_stats = Some(stats);
            }
        } else {
            // Drop old hold & session before shutdown; client is already
            // invalidated so Drop records unreachable counters with 0 remote ops.
            drop(self.current_hold.take());
            drop(self.session);
        }

        let drop_report = self.client.shutdown();
        let snap_dir_removed = remove_snap_dir(&self.snap_dir);

        ShutdownSummary {
            key,
            had_responsive_health,
            released_hold,
            final_stats,
            drop_report,
            snap_dir_removed,
        }
    }
}

fn classify_client_error(conn_gen: u64, op: &str, err: ServiceSessionError) -> M5SessionCallError {
    match err {
        ServiceSessionError::Timeout {
            connection_gen,
            op,
            timeout_ms,
            reaped,
        } => M5SessionCallError::Blocked {
            connection_gen,
            op,
            timeout_ms,
            reaped,
        },
        ServiceSessionError::Disconnected {
            connection_gen,
            op,
            reaped,
            detail,
        } => M5SessionCallError::Disconnected {
            connection_gen,
            op,
            reaped,
            detail,
        },
        ServiceSessionError::Frame { code, message } => M5SessionCallError::FrameOrIdentity {
            code: format!("m5.frame/{code}"),
            message,
        },
        ServiceSessionError::IdentityMismatch { code, message } => {
            M5SessionCallError::FrameOrIdentity {
                code: format!("m5.identity/{code}"),
                message,
            }
        }
        ServiceSessionError::Transport { code, message } => M5SessionCallError::Disconnected {
            connection_gen: conn_gen,
            op: op.to_string(),
            reaped: true,
            detail: format!("{code}: {message}"),
        },
        ServiceSessionError::Preparation { code, message } => {
            M5SessionCallError::Config(M5Error::new(format!("m5.config/{code}"), message))
        }
        other => M5SessionCallError::ServiceError {
            code: format!("m5.service/{}", other.code()),
            message: other.to_string(),
        },
    }
}

fn remove_snap_dir(path: &Path) -> bool {
    if !path.exists() {
        return true;
    }
    std::fs::remove_dir_all(path).is_ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<std::time::SystemTime>,
    #[cfg(unix)]
    ino: u64,
    #[cfg(unix)]
    dev: u64,
}

impl FileStamp {
    fn from_metadata(meta: &std::fs::Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Self {
            len: meta.len(),
            modified: meta.modified().ok(),
            #[cfg(unix)]
            ino: meta.ino(),
            #[cfg(unix)]
            dev: meta.dev(),
        }
    }
}

#[derive(Debug, Clone)]
struct ValidatedFrontendCache {
    frontend_dir: PathBuf,
    config: String,
    expected_identity: String,
    tool_path: PathBuf,
    tool_stamp: FileStamp,
    identity_bytes: Vec<u8>,
    manifest_bytes: Vec<u8>,
    driver_stamp: FileStamp,
    prepared: PreparedM5psFrontend,
}

/// Manages persistent `M5PS/1` connections separated by `(workspace_root,
/// config, frontend_dir, frontend_identity)`.
#[derive(Default)]
pub struct M5SessionManager {
    connections: BTreeMap<ConnectionKey, ManagedConnection>,
    frontend_cache: Option<ValidatedFrontendCache>,
}

impl M5SessionManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Validate runtime configuration or reuse a previously verified
    /// `PreparedM5psFrontend` when `tool`, `IDENTITY`, `MANIFEST`, and
    /// `session-driver` metadata are unchanged. Any change to `IDENTITY`,
    /// `MANIFEST`, `tool`, or `session-driver` metadata triggers a full
    /// `M5Config::validate_runtime()` (including full BLAKE3 hash of
    /// `session-driver`).
    pub fn validate_or_reuse_frontend(
        &mut self,
        config: &M5Config,
    ) -> Result<PreparedM5psFrontend, M5Error> {
        if let Some(cache) = &self.frontend_cache {
            if cache.frontend_dir == config.frontend
                && cache.config == config.config
                && cache.expected_identity == config.expected_identity
                && cache.tool_path == config.tool
            {
                let tool_ok = std::fs::metadata(&config.tool)
                    .ok()
                    .filter(|m| m.is_file())
                    .map(|m| FileStamp::from_metadata(&m))
                    .is_some_and(|s| s == cache.tool_stamp);
                let id_ok = std::fs::read(config.frontend.join("IDENTITY"))
                    .ok()
                    .is_some_and(|b| b == cache.identity_bytes);
                let manifest_ok = std::fs::read(config.frontend.join("MANIFEST"))
                    .ok()
                    .is_some_and(|b| b == cache.manifest_bytes);
                let driver_ok = std::fs::metadata(config.frontend.join("session-driver"))
                    .ok()
                    .filter(|m| m.is_file())
                    .map(|m| FileStamp::from_metadata(&m))
                    .is_some_and(|s| s == cache.driver_stamp);
                if tool_ok && id_ok && manifest_ok && driver_ok {
                    return Ok(cache.prepared.clone());
                }
            }
        }

        self.frontend_cache = None;
        let prepared = config.validate_runtime()?;
        if let (Ok(tool_meta), Ok(id_bytes), Ok(manifest_bytes), Ok(driver_meta)) = (
            std::fs::metadata(&config.tool),
            std::fs::read(config.frontend.join("IDENTITY")),
            std::fs::read(config.frontend.join("MANIFEST")),
            std::fs::metadata(config.frontend.join("session-driver")),
        ) {
            self.frontend_cache = Some(ValidatedFrontendCache {
                frontend_dir: config.frontend.clone(),
                config: config.config.clone(),
                expected_identity: config.expected_identity.clone(),
                tool_path: config.tool.clone(),
                tool_stamp: FileStamp::from_metadata(&tool_meta),
                identity_bytes: id_bytes,
                manifest_bytes,
                driver_stamp: FileStamp::from_metadata(&driver_meta),
                prepared: prepared.clone(),
            });
        }
        Ok(prepared)
    }

    /// Validate/reuse frontend and run Phase 1 (`ensure_connected` + `submit`)
    /// in a single blocking call off async Tokio threads.
    pub fn validate_and_submit_check(
        &mut self,
        key: &ConnectionKey,
        config: &M5Config,
        request_id: &str,
        snapshot: &ProjectSnapshot,
    ) -> Result<SubmittedCheck, M5SessionCallError> {
        let needs_reconnect = matches!(
            self.connections.get(key),
            Some(conn) if !conn.health.is_responsive() || !conn.client.invalidation().is_valid()
        );
        if needs_reconnect {
            // Force a full validate_runtime() (including session-driver hash) on reconnect.
            self.frontend_cache = None;
        }
        let prepared = self
            .validate_or_reuse_frontend(config)
            .map_err(M5SessionCallError::Config)?;
        self.submit_check(key, config, &prepared, request_id, snapshot)
    }

    pub fn connection_count(&self) -> usize {
        self.connections.len()
    }

    pub fn health(&self, key: &ConnectionKey) -> Option<&ServiceHealth> {
        self.connections.get(key).map(|c| &c.health)
    }

    pub fn connection_summary(&self, key: &ConnectionKey) -> Option<ConnectionSummary> {
        self.connections.get(key).map(|c| ConnectionSummary {
            connection_gen: c.client.connection_gen(),
            session_token: c.session.wire_token(),
            owner: c.session.owner().to_string(),
            reconnected_from: None,
            invalidation: c.client.invalidation(),
        })
    }

    /// Ensure a responsive connection exists for `key`, reconnecting with a
    /// strictly newer `connection_gen` if the previous connection was blocked,
    /// disconnected, or invalidated.
    pub fn ensure_connected(
        &mut self,
        key: &ConnectionKey,
        package: &str,
        config: &M5Config,
        prepared: &PreparedM5psFrontend,
    ) -> Result<ConnectionSummary, M5SessionCallError> {
        let mut reconnected_from = None;
        let need_spawn = match self.connections.get(key) {
            Some(conn) if conn.health.is_responsive() && conn.client.invalidation().is_valid() => {
                false
            }
            Some(_) => {
                if let Some(old) = self.connections.remove(key) {
                    reconnected_from = Some(old.client.connection_gen());
                    let _ = old.shutdown(key.clone());
                }
                true
            }
            None => true,
        };
        if need_spawn {
            let fresh = ManagedConnection::spawn(key, package, config, prepared)?;
            self.connections.insert(key.clone(), fresh);
        }
        let conn = self.connections.get(key).expect("connection just inserted");
        Ok(ConnectionSummary {
            connection_gen: conn.client.connection_gen(),
            session_token: conn.session.wire_token(),
            owner: conn.session.owner().to_string(),
            reconnected_from,
            invalidation: conn.client.invalidation(),
        })
    }

    /// Explicitly invalidate and reconnect `key`, opening a fresh persistent
    /// service process with a strictly newer `connection_gen`.
    pub fn invalidate_and_reconnect(
        &mut self,
        key: &ConnectionKey,
        package: &str,
        config: &M5Config,
        prepared: &PreparedM5psFrontend,
    ) -> Result<ConnectionSummary, M5SessionCallError> {
        self.frontend_cache = None;
        let old_gen = self.connections.remove(key).map(|old| {
            let g = old.client.connection_gen();
            let _ = old.shutdown(key.clone());
            g
        });
        let fresh = ManagedConnection::spawn(key, package, config, prepared)?;
        let summary = ConnectionSummary {
            connection_gen: fresh.client.connection_gen(),
            session_token: fresh.session.wire_token(),
            owner: fresh.session.owner().to_string(),
            reconnected_from: old_gen,
            invalidation: fresh.client.invalidation(),
        };
        self.connections.insert(key.clone(), fresh);
        Ok(summary)
    }

    /// Phase 1: ensure connection + `op=submit` on the workspace session.
    pub fn submit_check(
        &mut self,
        key: &ConnectionKey,
        config: &M5Config,
        prepared: &PreparedM5psFrontend,
        request_id: &str,
        snapshot: &ProjectSnapshot,
    ) -> Result<SubmittedCheck, M5SessionCallError> {
        let summary = self.ensure_connected(key, &snapshot.package, config, prepared)?;
        let conn = self.connections.get_mut(key).expect("connection exists");
        let session_snap = to_session_snapshot(request_id, snapshot);
        let pending = conn
            .client
            .submit(&mut conn.session, &session_snap)
            .map_err(|e| conn.apply_error("submit", e))?;
        Ok(SubmittedCheck {
            connection_gen: summary.connection_gen,
            session_token: summary.session_token,
            owner: summary.owner,
            seq: pending.seq(),
            request_id: request_id.to_string(),
            reconnected_from: summary.reconnected_from,
            invalidation: summary.invalidation,
            pending,
        })
    }

    /// Cancel a previously submitted check (revoking local publish eligibility
    /// first, then sending `op=cancel` if the connection is still live).
    pub fn cancel_submitted(
        &mut self,
        key: &ConnectionKey,
        submitted: &mut SubmittedCheck,
    ) -> Result<M5SessionReply, M5SessionCallError> {
        submitted.pending.revoke_local_publish();
        let Some(conn) = self.connections.get_mut(key) else {
            return Err(M5SessionCallError::Disconnected {
                connection_gen: submitted.connection_gen,
                op: "cancel".into(),
                reaped: true,
                detail: "connection no longer present".into(),
            });
        };
        conn.client
            .cancel(&mut conn.session, &mut submitted.pending)
            .map_err(|e| conn.apply_error("cancel", e))
    }

    /// Phase 2: `op=complete`, mint a fresh `ResultHold` on publish, and
    /// immediately release the previous `ResultHold` so hold/result slots stay
    /// bounded across continuous edits.
    pub fn complete_and_hold(
        &mut self,
        key: &ConnectionKey,
        submitted: SubmittedCheck,
        current_snapshot: &ProjectSnapshot,
        cur_frontend_override: Option<&str>,
        cancel_flag: bool,
    ) -> Result<CompletedCheck, M5SessionCallError> {
        let Some(conn) = self.connections.get_mut(key) else {
            return Err(M5SessionCallError::Disconnected {
                connection_gen: submitted.connection_gen,
                op: "complete".into(),
                reaped: true,
                detail: "connection no longer present".into(),
            });
        };
        let cur_session_snap = to_session_snapshot(&submitted.request_id, current_snapshot);
        let outcome = conn
            .client
            .complete(
                &mut conn.session,
                submitted.pending,
                &cur_session_snap,
                cur_frontend_override,
                cancel_flag,
            )
            .map_err(|e| conn.apply_error("complete", e))?;

        let mut active_hold_token = conn.current_hold.as_ref().map(|h| h.wire_hold_token());
        let mut active_result_ref = conn.current_hold.as_ref().map(|h| h.result_ref());
        let mut released_previous_hold = None;
        let mut stats = None;

        if let CheckOutcome::Published(ref published) = outcome {
            if let Ok(parsed_stats) =
                auto_host_runtime::service_session::parse_session_stats(&published.reply.stats)
            {
                stats = Some(parsed_stats);
            }
            // Mint a read-only hold on the newly published result, then
            // immediately release the previous hold so old result slots are
            // reclaimed promptly.
            let new_hold = conn
                .client
                .hold(&conn.session)
                .map_err(|e| conn.apply_error("hold", e))?;
            active_hold_token = Some(new_hold.wire_hold_token());
            active_result_ref = Some(new_hold.result_ref());
            let prev_hold = conn.current_hold.replace(new_hold);
            if let Some(old) = prev_hold {
                match conn.client.release_hold_for_session(&conn.session, old) {
                    Ok(release_outcome) => {
                        if let ReleaseOutcome::RemoteReleased { ref reply, .. } = release_outcome {
                            if let Ok(parsed) =
                                auto_host_runtime::service_session::parse_session_stats(
                                    &reply.stats,
                                )
                            {
                                stats = Some(parsed);
                            }
                        }
                        released_previous_hold = Some(release_outcome);
                    }
                    Err((_returned_hold, err)) => {
                        return Err(conn.apply_error("release", err));
                    }
                }
            }
        }

        Ok(CompletedCheck {
            connection_gen: conn.client.connection_gen(),
            session_token: conn.session.wire_token(),
            owner: conn.session.owner().to_string(),
            invalidation: conn.client.invalidation(),
            outcome,
            active_hold_token,
            active_result_ref,
            released_previous_hold,
            stats,
        })
    }

    /// Read the active held result for `key` (verifying read-only hold survival).
    pub fn read_active_hold(
        &mut self,
        key: &ConnectionKey,
    ) -> Result<Option<ServiceDiagnosticEnvelope>, M5SessionCallError> {
        let Some(conn) = self.connections.get_mut(key) else {
            return Ok(None);
        };
        let Some(hold) = conn.current_hold.as_ref() else {
            return Ok(None);
        };
        let env = conn
            .client
            .read_hold(hold)
            .map_err(|e| conn.apply_error("read_hold", e))?;
        Ok(Some(env))
    }

    /// Release any active hold on `key` (for example when all workspace
    /// documents have been closed) without tearing down the persistent process.
    pub fn release_active_hold_and_reset(
        &mut self,
        key: &ConnectionKey,
    ) -> Result<Option<SessionStats>, M5SessionCallError> {
        let Some(conn) = self.connections.get_mut(key) else {
            return Ok(None);
        };
        if !conn.health.is_responsive() || !conn.client.invalidation().is_valid() {
            drop(conn.current_hold.take());
            return Ok(None);
        }
        if let Some(hold) = conn.current_hold.take() {
            if let Err((_returned, err)) = conn.client.release_hold_for_session(&conn.session, hold)
            {
                return Err(conn.apply_error("release", err));
            }
        }
        let reply = conn
            .client
            .reset_session(&mut conn.session)
            .map_err(|e| conn.apply_error("reset", e))?;
        Ok(auto_host_runtime::service_session::parse_session_stats(&reply.stats).ok())
    }

    /// Query server-side `SessionStats` for `key`.
    pub fn stats(&mut self, key: &ConnectionKey) -> Result<SessionStats, M5SessionCallError> {
        let Some(conn) = self.connections.get_mut(key) else {
            return Err(M5SessionCallError::Disconnected {
                connection_gen: 0,
                op: "stats".into(),
                reaped: true,
                detail: "no active connection".into(),
            });
        };
        conn.client
            .stats()
            .map_err(|e| conn.apply_error("stats", e))
    }

    /// Shut down every managed persistent connection: explicitly release holds,
    /// close sessions, capture final stats and drop reports, reap process
    /// trees, and remove private snapshot directories.
    pub fn shutdown_all(&mut self) -> Vec<ShutdownSummary> {
        let drained: Vec<(ConnectionKey, ManagedConnection)> =
            std::mem::take(&mut self.connections).into_iter().collect();
        drained
            .into_iter()
            .map(|(key, conn)| conn.shutdown(key))
            .collect()
    }
}

impl Drop for M5SessionManager {
    fn drop(&mut self) {
        let _ = self.shutdown_all();
    }
}

// ---------------------------------------------------------------------------
// Publication admission & UTF-16 projection from held snapshot text
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct M5Publication {
    pub uri: String,
    pub version: i32,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone)]
pub struct M5Applied {
    pub connection_gen: u64,
    pub session_token: i64,
    pub seq: i64,
    pub request_id: String,
    pub publish_intent: PublishIntent,
    pub publications: Vec<M5Publication>,
    pub executed_total: i64,
}

#[derive(Debug, Clone)]
pub enum M5Admission {
    Applied(M5Applied),
    Cancelled,
    InvalidatedConnection(String),
    ConnectionMismatch,
    SessionMismatch,
    StaleEntry,
    DocumentsChanged,
    PackageChanged,
    ConfigChanged,
    FrontendChanged,
    Refused(ServiceRefusal),
    Invalid(String),
}

/// Strictly verify a completed `PublishableCheck` against the live workspace
/// state before emitting any LSP `publishDiagnostics` notification.
///
/// Only authorized, verified results with `PublishCleanClear` or
/// `PublishDiagnostics` produce `M5Admission::Applied`. UTF-8 byte spans are
/// converted to 0-based UTF-16 ranges solely from the exact held snapshot
/// source text via `auto_host_runtime::service_diagnostic::byte_span_to_utf16_range`.
#[allow(clippy::too_many_arguments)]
pub fn admit_m5_publication(
    expected_conn_gen: u64,
    invalidation: &ConnectionInvalidation,
    expected_session_token: i64,
    expected_request_id: &str,
    submitted_snapshot: &ProjectSnapshot,
    completed: &PublishableCheck,
    cancelled: bool,
    current_snapshot: Result<&ProjectSnapshot, &M5Error>,
    actual_frontend_identity: Option<&str>,
) -> M5Admission {
    if cancelled {
        return M5Admission::Cancelled;
    }
    if !invalidation.is_valid() {
        return M5Admission::InvalidatedConnection(
            invalidation
                .invalidation_reason()
                .unwrap_or_else(|| "connection invalidated".into()),
        );
    }
    if invalidation.connection_gen() != expected_conn_gen
        || completed.request.connection_gen() != expected_conn_gen
    {
        return M5Admission::ConnectionMismatch;
    }
    if completed.request.impl_choice() != AceImplChoice::Auto
        || completed.request.wire_impl_id() != EXPECTED_WIRE_IMPL
    {
        return M5Admission::Invalid(format!(
            "unexpected implementation choice `{}/{}`",
            completed.request.impl_choice(),
            completed.request.wire_impl_id()
        ));
    }
    if completed.request.session_token() != expected_session_token || completed.request.seq() <= 0 {
        return M5Admission::SessionMismatch;
    }
    if completed.request.request_id() != expected_request_id {
        return M5Admission::Invalid(format!(
            "request_id mismatch: expected `{expected_request_id}`, got `{}`",
            completed.request.request_id()
        ));
    }

    let current = match current_snapshot {
        Ok(cur) => cur,
        Err(_) => return M5Admission::DocumentsChanged,
    };

    if current.package != submitted_snapshot.package
        || completed.request.package() != current.package
    {
        return M5Admission::PackageChanged;
    }
    if current.config != submitted_snapshot.config || completed.request.config() != current.config {
        return M5Admission::ConfigChanged;
    }
    if current.frontend != submitted_snapshot.frontend
        || completed.request.frontend() != current.frontend
        || actual_frontend_identity != Some(current.frontend.as_str())
    {
        return M5Admission::FrontendChanged;
    }

    let cur_session_snap = to_session_snapshot(expected_request_id, current);
    if !completed
        .request
        .matches_current_snapshot(&cur_session_snap, &current.frontend)
        || current.docs != submitted_snapshot.docs
        || current.entry != submitted_snapshot.entry
        || current.entry_uri != submitted_snapshot.entry_uri
    {
        let sub_entry = submitted_snapshot
            .docs
            .iter()
            .find(|d| d.name == submitted_snapshot.entry);
        let cur_entry = current.docs.iter().find(|d| d.name == current.entry);
        return match (sub_entry, cur_entry) {
            (Some(a), Some(b)) if a != b => M5Admission::StaleEntry,
            _ => M5Admission::DocumentsChanged,
        };
    }

    // Re-verify PLAN-1470 diagnostic envelope & correlation invariants.
    let expected_corr = ExpectedCorrelation {
        request_id: Some(expected_request_id.to_string()),
        generation: Some(completed.request.seq() as u64),
        file_id: Some(current.entry.clone()),
        ..Default::default()
    };
    if let Err(err) = validate_correlation(&completed.envelope, &expected_corr) {
        return M5Admission::Invalid(format!("envelope correlation failed: {err}"));
    }

    match (
        completed.envelope.terminal,
        completed.envelope.publish_intent,
    ) {
        (ServiceTerminalKind::Success, PublishIntent::PublishCleanClear) => {
            if !completed.envelope.diagnostics.is_empty()
                || completed.per_file_diags.values().any(|v| !v.is_empty())
            {
                return M5Admission::Invalid(
                    "PublishCleanClear carried non-empty diagnostics".into(),
                );
            }
        }
        (ServiceTerminalKind::SourceDiagnostic, PublishIntent::PublishDiagnostics) => {
            if completed.envelope.diagnostics.is_empty()
                || completed.per_file_diags.values().all(Vec::is_empty)
            {
                return M5Admission::Invalid("PublishDiagnostics carried zero diagnostics".into());
            }
        }
        (terminal, intent) => {
            return M5Admission::Invalid(format!(
                "non-publishable terminal/intent pair ({terminal:?}, {intent:?})"
            ));
        }
    }

    if completed.per_file_counts.len() != current.docs.len() {
        return M5Admission::Invalid(format!(
            "publish batch file count {} does not match open document count {}",
            completed.per_file_counts.len(),
            current.docs.len()
        ));
    }
    let mut publications = Vec::with_capacity(current.docs.len());
    for doc in &current.docs {
        let Some(&expected_count) = completed.per_file_counts.get(&doc.name) else {
            return M5Admission::Invalid(format!("publish batch missing file `{}`", doc.name));
        };
        let raw_diags = completed
            .per_file_diags
            .get(&doc.name)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if raw_diags.len() as i64 != expected_count {
            return M5Admission::Invalid(format!(
                "file `{}` publish count {expected_count} != diagnostic count {}",
                doc.name,
                raw_diags.len()
            ));
        }
        if completed.envelope.publish_intent == PublishIntent::PublishCleanClear
            && !raw_diags.is_empty()
        {
            return M5Admission::Invalid(format!(
                "clean clear carried diagnostics for `{}`",
                doc.name
            ));
        }

        let mut lsp_diags = Vec::with_capacity(raw_diags.len());
        for diag in raw_diags {
            if diag.file != doc.name {
                return M5Admission::Invalid(format!(
                    "diagnostic file `{}` does not match owning document `{}`",
                    diag.file, doc.name
                ));
            }
            let utf16 = match byte_span_to_utf16_range(&doc.content, diag.span) {
                Ok(r) => r,
                Err(err) => {
                    return M5Admission::Invalid(format!("invalid span in `{}`: {err}", doc.name));
                }
            };
            if utf16 != diag.utf16 {
                return M5Admission::Invalid(format!(
                    "UTF-16 range mismatch in `{}`: held={utf16:?}, reported={:?}",
                    doc.name, diag.utf16
                ));
            }
            let start = diag.span.start as usize;
            let end = diag.span.end as usize;
            if doc.content.get(start..end) != Some(diag.slice.as_str()) {
                return M5Admission::Invalid(format!(
                    "slice mismatch in `{}` at {start}..{end}",
                    doc.name
                ));
            }
            let message = if diag.slice.is_empty() {
                diag.code.clone()
            } else {
                format!("{}: {}", diag.code, diag.slice)
            };
            lsp_diags.push(Diagnostic {
                range: Range {
                    start: Position {
                        line: utf16.start.line,
                        character: utf16.start.col,
                    },
                    end: Position {
                        line: utf16.end.line,
                        character: utf16.end.col,
                    },
                },
                severity: Some(DiagnosticSeverity::ERROR),
                code: Some(NumberOrString::String(diag.code.clone())),
                code_description: None,
                source: Some(DIAGNOSTIC_SOURCE.to_string()),
                message,
                related_information: None,
                tags: None,
                data: None,
            });
        }

        let version = i32::try_from(doc.version).unwrap_or(i32::MAX);
        publications.push(M5Publication {
            uri: doc.uri.clone(),
            version,
            diagnostics: lsp_diags,
        });
    }

    M5Admission::Applied(M5Applied {
        connection_gen: completed.request.connection_gen(),
        session_token: completed.request.session_token(),
        seq: completed.request.seq(),
        request_id: completed.request.request_id().to_string(),
        publish_intent: completed.envelope.publish_intent,
        publications,
        executed_total: completed.executed_total,
    })
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use auto_host_runtime::service_session::CONFIG_ORDINARY;
    use std::collections::HashMap;

    fn hex64(seed: &str) -> String {
        blake3::hash(seed.as_bytes()).to_hex().to_string()
    }

    fn map_lookup<'a>(
        pairs: &'a [(&'a str, &'a str)],
    ) -> impl Fn(&str) -> Result<Option<String>, M5Error> + 'a {
        let map: HashMap<&str, &str> = pairs.iter().copied().collect();
        move |name: &str| Ok(map.get(name).map(|v| (*v).to_string()))
    }

    fn make_synthetic_frontend(dir: &Path, config: &str) -> PreparedM5psFrontend {
        std::fs::create_dir_all(dir).unwrap();
        let exe_bytes = b"#!/bin/sh\nexit 0\n";
        let driver = dir.join("session-driver");
        std::fs::write(&driver, exe_bytes).unwrap();
        let sources = hex64("synthetic-sources");
        let manifest = format!(
            "m5ps-frontend/1\nsources\t{sources}\nconfig\t{config}\nentry\tmain\nexe\t{}\t{}\n",
            exe_bytes.len(),
            blake3::hash(exe_bytes).to_hex()
        );
        let identity = blake3::hash(format!("m5ps/native-frontend/1|{manifest}").as_bytes())
            .to_hex()
            .to_string();
        std::fs::write(dir.join("MANIFEST"), &manifest).unwrap();
        std::fs::write(dir.join("IDENTITY"), format!("{identity}\n")).unwrap();
        PreparedM5psFrontend::load(dir, config).unwrap()
    }

    fn sample_project_snapshot(
        root: &Path,
        util_text: &str,
        util_version: i32,
        util_epoch: u64,
        frontend: &str,
    ) -> ProjectSnapshot {
        let main_uri = url::Url::from_file_path(root.join("main.at"))
            .unwrap()
            .to_string();
        let util_uri = url::Url::from_file_path(root.join("util.at"))
            .unwrap()
            .to_string();
        let docs = vec![
            DocumentSnapshot {
                uri: main_uri.clone(),
                version: 1,
                generation: 1,
                open_epoch: 1,
                content: "use ws.util.hello\nfn main() int { return hello() }\n".to_string(),
            },
            DocumentSnapshot {
                uri: util_uri,
                version: util_version,
                generation: util_version as u64,
                open_epoch: util_epoch,
                content: util_text.to_string(),
            },
        ];
        snapshot_from_documents(&docs, Some(root), &main_uri, CONFIG_ORDINARY, frontend).unwrap()
    }

    #[test]
    fn selection_parses_disabled_valid_invalid_and_mutual_exclusion() {
        let id = hex64("fe-m5");
        let abs_root = std::env::temp_dir().join("ui-294-sel");
        let abs_tool = abs_root.join("m5-project-session");
        let abs_tool_s = abs_tool.to_string_lossy().into_owned();
        let abs_fe = abs_root.join("fe");
        let abs_fe_s = abs_fe.to_string_lossy().into_owned();
        let abs_m4 = abs_root.join("m4");
        let abs_fe4 = abs_root.join("fe4");
        assert!(M5Selection::from_lookup(map_lookup(&[])).is_disabled());

        // Missing fields
        match M5Selection::from_lookup(map_lookup(&[(ENV_TOOL, abs_tool_s.as_str())])) {
            M5Selection::Invalid(err) => assert_eq!(err.code, "m5.config/incomplete"),
            other => panic!("expected incomplete error, got {other:?}"),
        }

        // Relative tool path
        match M5Selection::from_lookup(map_lookup(&[
            (ENV_TOOL, "rel/m5-project-session"),
            (ENV_FRONTEND, abs_fe_s.as_str()),
            (ENV_IDENTITY, &id),
            (ENV_CONFIG, "rules-v1"),
        ])) {
            M5Selection::Invalid(err) => assert_eq!(err.code, "m5.config/invalid-tool-path"),
            other => panic!("expected invalid-tool-path, got {other:?}"),
        }

        // Bad identity
        match M5Selection::from_lookup(map_lookup(&[
            (ENV_TOOL, abs_tool_s.as_str()),
            (ENV_FRONTEND, abs_fe_s.as_str()),
            (ENV_IDENTITY, "NOT_HEX_64"),
            (ENV_CONFIG, "rules-v1"),
        ])) {
            M5Selection::Invalid(err) => assert_eq!(err.code, "m5.config/invalid-identity"),
            other => panic!("expected invalid-identity, got {other:?}"),
        }

        // Bad timeout
        match M5Selection::from_lookup(map_lookup(&[
            (ENV_TOOL, abs_tool_s.as_str()),
            (ENV_FRONTEND, abs_fe_s.as_str()),
            (ENV_IDENTITY, &id),
            (ENV_CONFIG, "rules-v1"),
            (ENV_TIMEOUT_MS, "999999"),
        ])) {
            M5Selection::Invalid(err) => assert_eq!(err.code, "m5.config/invalid-timeout"),
            other => panic!("expected invalid-timeout, got {other:?}"),
        }

        // Valid M5 config
        let enabled = M5Selection::from_lookup(map_lookup(&[
            (ENV_TOOL, abs_tool_s.as_str()),
            (ENV_FRONTEND, abs_fe_s.as_str()),
            (ENV_IDENTITY, &id),
            (ENV_CONFIG, "rules-v1"),
            (ENV_TIMEOUT_MS, "8000"),
        ]));
        let cfg = match enabled.clone() {
            M5Selection::Enabled(cfg) => cfg,
            other => panic!("expected Enabled, got {other:?}"),
        };
        assert_eq!(cfg.timeout, Duration::from_millis(8000));
        assert_eq!(cfg.config, "rules-v1");

        // Mutual exclusion: M4 + M5 -> Conflict (even if one is partial/Invalid)
        let m4_invalid = M4Selection::Invalid(M4Error::new("m4.config/incomplete", "partial"));
        match DiagnosticsSelection::resolve(m4_invalid, enabled.clone()) {
            DiagnosticsSelection::Conflict(err) => assert_eq!(err.code, "m5.config/conflict"),
            other => panic!("expected Conflict, got {other:?}"),
        }
        let m4_enabled = M4Selection::Enabled(Arc::new(M4Config {
            tool: abs_m4,
            frontend: abs_fe4,
            expected_identity: id.clone(),
            config: "rules-v1".into(),
            snap_root: None,
            timeout: Duration::from_secs(15),
        }));
        match DiagnosticsSelection::resolve(m4_enabled, enabled) {
            DiagnosticsSelection::Conflict(err) => assert_eq!(err.code, "m5.config/conflict"),
            other => panic!("expected Conflict, got {other:?}"),
        }
        assert!(
            DiagnosticsSelection::resolve(M4Selection::Disabled, M5Selection::Disabled)
                .is_default_race()
        );
    }

    #[test]
    fn runtime_preflight_validates_tool_manifest_identity_config_and_driver() {
        let base =
            std::env::temp_dir().join(format!("ui-294-unit-preflight-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let fe_dir = base.join("fe");
        let tool_path = base.join("fake-m5");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(&tool_path, b"#!/bin/sh\nexit 0\n").unwrap();
        let prep = make_synthetic_frontend(&fe_dir, CONFIG_ORDINARY);

        let good_cfg = M5Config {
            tool: tool_path.clone(),
            frontend: fe_dir.clone(),
            expected_identity: prep.identity.clone(),
            config: CONFIG_ORDINARY.into(),
            snap_root: None,
            timeout: DEFAULT_CHECK_TIMEOUT,
        };
        assert_eq!(good_cfg.validate_runtime().unwrap().identity, prep.identity);

        // Wrong recorded identity
        let mut bad_id = good_cfg.clone();
        bad_id.expected_identity = hex64("wrong");
        assert_eq!(
            bad_id.validate_runtime().unwrap_err().code,
            "m5.config/frontend-identity-mismatch"
        );

        // Wrong config vs MANIFEST
        let mut bad_cfg = good_cfg.clone();
        bad_cfg.config = "rules-age-component-v1".into();
        assert_eq!(
            bad_cfg.validate_runtime().unwrap_err().code,
            "m5.config/frontend-config-mismatch"
        );

        // Tampered session-driver bytes
        std::fs::write(fe_dir.join("session-driver"), b"tampered").unwrap();
        assert_eq!(
            good_cfg.validate_runtime().unwrap_err().code,
            "m5.config/frontend-corrupt"
        );

        // Cached validate_or_reuse_frontend hits cache when unchanged and
        // immediately catches mid-session IDENTITY and session-driver tampering.
        let fe_dir2 = base.join("fe-cache");
        let prep2 = make_synthetic_frontend(&fe_dir2, CONFIG_ORDINARY);
        let cache_cfg = M5Config {
            tool: tool_path,
            frontend: fe_dir2.clone(),
            expected_identity: prep2.identity.clone(),
            config: CONFIG_ORDINARY.into(),
            snap_root: None,
            timeout: DEFAULT_CHECK_TIMEOUT,
        };
        let mut mgr = M5SessionManager::new();
        assert_eq!(
            mgr.validate_or_reuse_frontend(&cache_cfg).unwrap().identity,
            prep2.identity
        );
        // Second call reuses cache cleanly
        assert_eq!(
            mgr.validate_or_reuse_frontend(&cache_cfg).unwrap().identity,
            prep2.identity
        );
        // Tamper IDENTITY -> immediately caught
        std::fs::write(fe_dir2.join("IDENTITY"), format!("{}\n", hex64("bad-id"))).unwrap();
        assert_eq!(
            mgr.validate_or_reuse_frontend(&cache_cfg).unwrap_err().code,
            "m5.config/frontend-corrupt"
        );
        // Restore IDENTITY, re-populate cache, then tamper session-driver (different length) -> caught
        std::fs::write(fe_dir2.join("IDENTITY"), format!("{}\n", prep2.identity)).unwrap();
        assert_eq!(
            mgr.validate_or_reuse_frontend(&cache_cfg).unwrap().identity,
            prep2.identity
        );
        std::fs::write(fe_dir2.join("session-driver"), b"tampered-driver").unwrap();
        assert_eq!(
            mgr.validate_or_reuse_frontend(&cache_cfg).unwrap_err().code,
            "m5.config/frontend-corrupt"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn mock_blocked_and_disconnected_service_reap_and_invalidate() {
        use std::os::unix::fs::PermissionsExt;

        let base = std::env::temp_dir().join(format!("ui-294-unit-health-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let ws = base.join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        let fe_dir = base.join("fe");
        let prep = make_synthetic_frontend(&fe_dir, CONFIG_ORDINARY);

        // 1) Blocked service that hangs on open -> Timeout -> Blocked & reaped
        let hang_tool = base.join("hang-m5");
        let gc_pid_file = base.join("gc.pid");
        std::fs::write(
            &hang_tool,
            format!(
                "#!/bin/sh\nsleep 30 &\necho $! > {}\nwait\n",
                gc_pid_file.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&hang_tool, std::fs::Permissions::from_mode(0o755)).unwrap();

        let cfg = M5Config {
            tool: hang_tool,
            frontend: fe_dir.clone(),
            expected_identity: prep.identity.clone(),
            config: CONFIG_ORDINARY.into(),
            snap_root: Some(base.join("snaps")),
            timeout: Duration::from_millis(250),
        };
        let key = ConnectionKey::new(ws.clone(), &cfg);
        let snap = sample_project_snapshot(
            &ws,
            "pub fn hello() int { return 1 }\n",
            1,
            1,
            &prep.identity,
        );
        let mut mgr = M5SessionManager::new();
        let err = mgr
            .submit_check(&key, &cfg, &prep, "req-hang", &snap)
            .unwrap_err();
        assert!(
            matches!(err, M5SessionCallError::Blocked { reaped: true, .. }),
            "expected Blocked with reaped=true, got {err:?}"
        );
        // Verify grandchild sleep process was reaped too!
        if let Ok(pid_txt) = std::fs::read_to_string(&gc_pid_file) {
            if let Ok(pid) = pid_txt.trim().parse::<i32>() {
                extern "C" {
                    fn kill(pid: i32, sig: i32) -> i32;
                }
                let alive = unsafe { kill(pid, 0) == 0 };
                assert!(!alive, "grandchild pid {pid} must be reaped after timeout");
            }
        }

        // 2) Immediately exiting service -> Disconnected
        let exit_tool = base.join("exit-m5");
        std::fs::write(&exit_tool, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&exit_tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let cfg2 = M5Config {
            tool: exit_tool,
            ..cfg
        };
        let err2 = mgr
            .submit_check(&key, &cfg2, &prep, "req-exit", &snap)
            .unwrap_err();
        assert!(
            matches!(err2, M5SessionCallError::Disconnected { reaped: true, .. }),
            "expected Disconnected with reaped=true, got {err2:?}"
        );

        let _ = mgr.shutdown_all();
        // Verify snap_root has no leftover directories
        let snaps = base.join("snaps");
        if snaps.exists() {
            assert_eq!(std::fs::read_dir(&snaps).unwrap().count(), 0);
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
