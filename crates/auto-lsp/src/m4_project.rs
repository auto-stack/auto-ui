//! PLAN-289: explicit, opt-in adapter for the generated AACE project check
//! (`m4-project-check`, PLAN-1440) used as the auto-lsp diagnostics backend.
//!
//! The default RACE diagnostics path stays untouched. When the four explicit
//! startup settings are supplied, every check runs one isolated
//! `m4-project-check check` process over the in-memory open-document snapshot,
//! verifies the complete `M4PC/1` response frame and publishes only a result
//! that still belongs to the current document set, versions, open epochs,
//! configuration and generated-package identity. Any failure, rejection,
//! malformed frame, timeout, cancellation or stale delivery publishes and
//! clears nothing; it is reported and the previous diagnostics are kept.
//!
//! Startup configuration (environment; all four required together):
//! - `AUTO_LSP_M4_PROJECT_CHECK_TOOL`: absolute path to `m4-project-check`
//! - `AUTO_LSP_M4_PROJECT_CHECK_FRONTEND`: absolute path to the prepared
//!   generated-package directory (`units.bin`, `MANIFEST`, `IDENTITY`)
//! - `AUTO_LSP_M4_PROJECT_CHECK_IDENTITY`: the externally recorded 64-char
//!   blake3 identity that `FRONTEND/IDENTITY` must match
//! - `AUTO_LSP_M4_PROJECT_CHECK_CONFIG`: config key echoed into the request
//! - optional `AUTO_LSP_M4_PROJECT_CHECK_SNAP_ROOT`: base directory under
//!   which the adapter creates (and always removes) a private per-request
//!   snapshot root passed to the tool via `--snap-root`
//! - optional `AUTO_LSP_M4_PROJECT_CHECK_TIMEOUT_MS`: check deadline in
//!   1..=30000 ms (default 15000 ms).
//!
//! Giving none of the four leaves the server on the existing diagnostics path.
//! Giving only some, or invalid values, selects the M4 backend in an invalid
//! state: it reports the configuration error and never falls back to RACE.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::Notify;
use tower_lsp_server::ls_types::{Diagnostic, DiagnosticSeverity, NumberOrString, Position, Range};

use crate::diagnostics::{synthetic_package, DocumentSnapshot};

pub const ENV_TOOL: &str = "AUTO_LSP_M4_PROJECT_CHECK_TOOL";
pub const ENV_FRONTEND: &str = "AUTO_LSP_M4_PROJECT_CHECK_FRONTEND";
pub const ENV_IDENTITY: &str = "AUTO_LSP_M4_PROJECT_CHECK_IDENTITY";
pub const ENV_CONFIG: &str = "AUTO_LSP_M4_PROJECT_CHECK_CONFIG";
pub const ENV_SNAP_ROOT: &str = "AUTO_LSP_M4_PROJECT_CHECK_SNAP_ROOT";
pub const ENV_TIMEOUT_MS: &str = "AUTO_LSP_M4_PROJECT_CHECK_TIMEOUT_MS";

pub const ENV_NAMES: [&str; 4] = [ENV_TOOL, ENV_FRONTEND, ENV_IDENTITY, ENV_CONFIG];

pub const PROTOCOL: &str = "M4PC/1";
pub const REQUEST_VERSION: i64 = 1;
pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_FILES: usize = 64;
pub const MAX_FILE_BYTES: usize = 524_288;
pub const MAX_TOTAL_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_NAME_BYTES: usize = 128;
pub const MAX_TOKEN_BYTES: usize = 64;
/// Default check budget: the real generated check measures ~4.1 s on Spark,
/// so 15 s leaves headroom under shared-host load while staying below the
/// tool's own 30 s wall limit. Override with `ENV_TIMEOUT_MS` (1..=30000 ms).
pub const DEFAULT_CHECK_TIMEOUT: Duration = Duration::from_secs(15);
pub const MAX_CHECK_TIMEOUT_MS: u64 = 30_000;

const DIAGNOSTIC_SOURCE: &str = "aace";

/// A named host-side failure (configuration, request, transport, payload or
/// tool failure). `code` is stable enough for tests and logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct M4Error {
    pub code: String,
    pub message: String,
}

impl M4Error {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        M4Error {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for M4Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.message.is_empty() {
            write!(f, "{}", self.code)
        } else {
            write!(f, "{}: {}", self.code, self.message)
        }
    }
}

fn is_token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_TOKEN_BYTES
        && s.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Protocol plain file name rule (also enforced before the tool sees it).
fn is_plain_file_name(s: &str) -> bool {
    s.len() > 3
        && s.len() <= MAX_NAME_BYTES
        && s.ends_with(".at")
        && !s.starts_with('.')
        && !s.contains("..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
}

// ---------------------------------------------------------------------------
// Explicit startup configuration
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct M4Config {
    pub tool: PathBuf,
    pub frontend: PathBuf,
    pub expected_identity: String,
    pub config: String,
    pub snap_root: Option<PathBuf>,
    pub timeout: Duration,
}

#[derive(Debug, Clone)]
pub enum M4Selection {
    Disabled,
    Invalid(M4Error),
    Enabled(Arc<M4Config>),
}

impl M4Selection {
    /// Read the explicit startup selection from the process environment.
    /// No required variable set => Disabled; a partial/invalid selection =>
    /// Invalid (never a silent fallback to the default backend).
    pub fn from_env() -> Self {
        match parse_env_selection() {
            Ok(None) => M4Selection::Disabled,
            Ok(Some(config)) => M4Selection::Enabled(Arc::new(config)),
            Err(err) => M4Selection::Invalid(err),
        }
    }

    pub fn is_disabled(&self) -> bool {
        matches!(self, M4Selection::Disabled)
    }
}

fn read_env(name: &str) -> Result<Option<String>, M4Error> {
    match std::env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => Err(M4Error::new(
            "m4.config/invalid-env",
            format!("{name} is not valid UTF-8"),
        )),
    }
}

fn parse_env_selection() -> Result<Option<M4Config>, M4Error> {
    let tool = read_env(ENV_TOOL)?;
    let frontend = read_env(ENV_FRONTEND)?;
    let identity = read_env(ENV_IDENTITY)?;
    let config = read_env(ENV_CONFIG)?;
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
        return Err(M4Error::new(
            "m4.config/incomplete",
            format!(
                "explicit M4 diagnostics selection is missing {}",
                missing.join(", ")
            ),
        ));
    }

    let snap_root = match read_env(ENV_SNAP_ROOT)? {
        Some(value) if value.is_empty() => {
            return Err(M4Error::new(
                "m4.config/invalid-snap-root",
                format!("{ENV_SNAP_ROOT} is set but empty"),
            ))
        }
        Some(value) => Some(PathBuf::from(value)),
        None => None,
    };

    let timeout = match read_env(ENV_TIMEOUT_MS)? {
        Some(value) if value.is_empty() => {
            return Err(M4Error::new(
                "m4.config/invalid-timeout",
                format!("{ENV_TIMEOUT_MS} is set but empty"),
            ))
        }
        Some(value) => {
            if value.len() > 6 || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(M4Error::new(
                    "m4.config/invalid-timeout",
                    format!("{ENV_TIMEOUT_MS} must be an integer number of milliseconds"),
                ));
            }
            let ms = value.parse::<u64>().map_err(|_| {
                M4Error::new(
                    "m4.config/invalid-timeout",
                    format!("{ENV_TIMEOUT_MS} must be an integer number of milliseconds"),
                )
            })?;
            if ms == 0 || ms > MAX_CHECK_TIMEOUT_MS {
                return Err(M4Error::new(
                    "m4.config/invalid-timeout",
                    format!("{ENV_TIMEOUT_MS} must be in 1..={MAX_CHECK_TIMEOUT_MS} ms"),
                ));
            }
            Duration::from_millis(ms)
        }
        None => DEFAULT_CHECK_TIMEOUT,
    };

    let tool = PathBuf::from(tool.unwrap_or_default());
    if !tool.is_absolute() {
        return Err(M4Error::new(
            "m4.config/invalid-tool-path",
            format!("{ENV_TOOL} must be an absolute path"),
        ));
    }
    let frontend = PathBuf::from(frontend.unwrap_or_default());
    if !frontend.is_absolute() {
        return Err(M4Error::new(
            "m4.config/invalid-frontend-path",
            format!("{ENV_FRONTEND} must be an absolute directory path"),
        ));
    }
    let expected_identity = identity.unwrap_or_default();
    if !is_hex64(&expected_identity) {
        return Err(M4Error::new(
            "m4.config/invalid-identity",
            format!("{ENV_IDENTITY} must be 64 lowercase hexadecimal characters"),
        ));
    }
    let config = config.unwrap_or_default();
    if !is_token(&config) {
        return Err(M4Error::new(
            "m4.config/invalid-config-key",
            format!("{ENV_CONFIG} must be a printable token up to {MAX_TOKEN_BYTES} bytes"),
        ));
    }
    if let Some(path) = &snap_root {
        if !path.is_absolute() {
            return Err(M4Error::new(
                "m4.config/invalid-snap-root",
                format!("{ENV_SNAP_ROOT} must be an absolute path"),
            ));
        }
    }

    Ok(Some(M4Config {
        tool,
        frontend,
        expected_identity,
        config,
        snap_root,
        timeout,
    }))
}

impl M4Config {
    pub fn actual_frontend_identity(&self) -> Result<String, M4Error> {
        let identity_path = self.frontend.join("IDENTITY");
        let raw = std::fs::read_to_string(&identity_path).map_err(|e| {
            M4Error::new(
                "m4.config/frontend-missing",
                format!("cannot read {}: {e}", identity_path.display()),
            )
        })?;
        let actual = raw.trim();
        if !is_hex64(actual) {
            return Err(M4Error::new(
                "m4.config/frontend-identity-invalid",
                format!("{} is not a 64-character identity", identity_path.display()),
            ));
        }
        Ok(actual.to_string())
    }

    /// Runtime preflight: absolute existing tool, prepared frontend files and
    /// the externally recorded identity. Failure is reported before spawning
    /// anything and never falls back to the default backend.
    pub fn validate_runtime(&self) -> Result<(), M4Error> {
        let tool_meta = std::fs::metadata(&self.tool).map_err(|e| {
            M4Error::new(
                "m4.config/tool-missing",
                format!("{}: {e}", self.tool.display()),
            )
        })?;
        if !tool_meta.is_file() {
            return Err(M4Error::new(
                "m4.config/tool-missing",
                format!("{} is not a file", self.tool.display()),
            ));
        }
        let frontend_meta = std::fs::metadata(&self.frontend).map_err(|e| {
            M4Error::new(
                "m4.config/frontend-missing",
                format!("{}: {e}", self.frontend.display()),
            )
        })?;
        if !frontend_meta.is_dir() {
            return Err(M4Error::new(
                "m4.config/frontend-missing",
                format!("{} is not a directory", self.frontend.display()),
            ));
        }
        let actual = self.actual_frontend_identity()?;
        if actual != self.expected_identity {
            return Err(M4Error::new(
                "m4.config/frontend-identity-mismatch",
                format!(
                    "recorded identity {} does not match {} ({})",
                    self.expected_identity,
                    self.frontend.join("IDENTITY").display(),
                    actual
                ),
            ));
        }
        for name in ["MANIFEST", "units.bin"] {
            let path = self.frontend.join(name);
            if !path.is_file() {
                return Err(M4Error::new(
                    "m4.config/frontend-missing",
                    format!("{} is missing", path.display()),
                ));
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// In-memory project snapshot and request encoding
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectDoc {
    pub uri: String,
    pub name: String,
    pub version: i64,
    pub epoch: i64,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSnapshot {
    pub package: String,
    pub entry_uri: String,
    pub entry: String,
    pub config: String,
    pub frontend: String,
    /// Request inventory order: the entry document first, then the remaining
    /// documents sorted by plain file name.
    pub docs: Vec<ProjectDoc>,
}

fn uri_to_file_path(uri: &str) -> Option<PathBuf> {
    let url = url::Url::parse(uri).ok()?;
    if url.scheme() != "file" {
        return None;
    }
    url.to_file_path().ok()
}

impl ProjectSnapshot {
    /// Capture the in-memory open documents as one protocol project snapshot.
    ///
    /// The M4PC/1 protocol expresses plain file names only and materializes
    /// them flat in its private snapshot directory. Therefore every open
    /// document must be a direct child of the workspace root with a plain
    /// `.at` name. Same-name conflicts, documents from other projects,
    /// nested/unsupported paths and limit violations are rejected by name
    /// before any process is started — URI and file name mapping stays 1:1.
    pub fn from_documents(
        docs: &[DocumentSnapshot],
        root: Option<&Path>,
        entry_uri: &str,
        config: &str,
        frontend: &str,
    ) -> Result<Self, M4Error> {
        if docs.is_empty() || docs.len() > MAX_FILES {
            return Err(M4Error::new(
                "m4.request/bad-file-count",
                format!(
                    "{} open document(s); the protocol accepts 1..={MAX_FILES}",
                    docs.len()
                ),
            ));
        }
        let root = root.ok_or_else(|| {
            M4Error::new(
                "m4.request/no-workspace-root",
                "the workspace root has not been announced",
            )
        })?;
        if !root.is_absolute() {
            return Err(M4Error::new(
                "m4.request/unsupported-root",
                format!("workspace root {} is not absolute", root.display()),
            ));
        }
        if !is_token(config) {
            return Err(M4Error::new(
                "m4.request/bad-config",
                "the configured check key is not a protocol token",
            ));
        }
        if !is_hex64(frontend) {
            return Err(M4Error::new(
                "m4.request/bad-frontend",
                "the expected frontend identity is not 64 lowercase hex characters",
            ));
        }
        let package = synthetic_package(Some(root));
        if !is_token(&package) {
            return Err(M4Error::new(
                "m4.request/bad-package",
                format!("workspace package `{package}` is not a protocol token"),
            ));
        }

        let mut names: BTreeMap<String, String> = BTreeMap::new();
        let mut project_docs: Vec<ProjectDoc> = Vec::with_capacity(docs.len());
        let mut total = 0usize;
        for doc in docs {
            let path = uri_to_file_path(&doc.uri).ok_or_else(|| {
                M4Error::new(
                    "m4.request/unsupported-uri",
                    format!("{} is not a file URI", doc.uri),
                )
            })?;
            if !path.starts_with(root) {
                return Err(M4Error::new(
                    "m4.request/cross-project",
                    format!(
                        "{} is outside workspace root {}",
                        path.display(),
                        root.display()
                    ),
                ));
            }
            if path.parent() != Some(root) {
                return Err(M4Error::new(
                    "m4.request/unsupported-path",
                    format!(
                        "{} is not a direct child of the workspace root; M4PC/1 only carries plain file names",
                        path.display()
                    ),
                ));
            }
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_string)
                .ok_or_else(|| {
                    M4Error::new(
                        "m4.request/unsupported-path",
                        format!("{} has no UTF-8 file name", path.display()),
                    )
                })?;
            if !is_plain_file_name(&name) {
                return Err(M4Error::new(
                    "m4.request/unsupported-path",
                    format!("{name} is not a plain .at file name"),
                ));
            }
            if let Some(previous) = names.insert(name.clone(), doc.uri.clone()) {
                return Err(M4Error::new(
                    "m4.request/duplicate-file",
                    format!("{name} maps to both {previous} and {}", doc.uri),
                ));
            }
            if doc.version < 1 {
                return Err(M4Error::new(
                    "m4.request/bad-version-number",
                    format!(
                        "{name} has version {}; the protocol requires >= 1",
                        doc.version
                    ),
                ));
            }
            if doc.open_epoch < 1 {
                return Err(M4Error::new(
                    "m4.request/bad-epoch",
                    format!("{name} has open epoch 0; the protocol requires >= 1"),
                ));
            }
            let bytes = doc.content.as_bytes();
            if bytes.len() > MAX_FILE_BYTES {
                return Err(M4Error::new(
                    "m4.request/file-too-large",
                    format!(
                        "{name} is {} bytes; the per-document limit is {MAX_FILE_BYTES}",
                        bytes.len()
                    ),
                ));
            }
            total += bytes.len();
            if total > MAX_TOTAL_BYTES {
                return Err(M4Error::new(
                    "m4.request/too-large",
                    format!("open documents exceed the {MAX_TOTAL_BYTES}-byte total limit"),
                ));
            }
            project_docs.push(ProjectDoc {
                uri: doc.uri.clone(),
                name,
                version: doc.version as i64,
                epoch: doc.open_epoch as i64,
                content: doc.content.clone(),
            });
        }

        let entry_position = project_docs
            .iter()
            .position(|doc| doc.uri == entry_uri)
            .ok_or_else(|| {
                M4Error::new(
                    "m4.request/missing-entry",
                    format!("entry {entry_uri} is not part of the open document snapshot"),
                )
            })?;
        let entry_doc = project_docs.remove(entry_position);
        let entry = entry_doc.name.clone();
        project_docs.sort_by(|a, b| a.name.cmp(&b.name));
        project_docs.insert(0, entry_doc);

        Ok(ProjectSnapshot {
            package,
            entry_uri: entry_uri.to_string(),
            entry,
            config: config.to_string(),
            frontend: frontend.to_string(),
            docs: project_docs,
        })
    }

    /// Frame-size sanity checks independent of any filesystem state.
    pub fn validate_for_request(&self) -> Result<(), M4Error> {
        if self.docs.is_empty() || self.docs.len() > MAX_FILES {
            return Err(M4Error::new(
                "m4.request/bad-file-count",
                "the snapshot must contain 1..=64 documents",
            ));
        }
        if !is_token(&self.package) {
            return Err(M4Error::new(
                "m4.request/bad-package",
                "invalid package token",
            ));
        }
        if !is_token(&self.config) {
            return Err(M4Error::new(
                "m4.request/bad-config",
                "invalid config token",
            ));
        }
        if !is_hex64(&self.frontend) {
            return Err(M4Error::new(
                "m4.request/bad-frontend",
                "invalid frontend identity",
            ));
        }
        if !is_plain_file_name(&self.entry) {
            return Err(M4Error::new(
                "m4.request/missing-entry",
                "invalid entry file name",
            ));
        }
        let mut names = BTreeSet::new();
        let mut total = 0usize;
        for doc in &self.docs {
            if !is_plain_file_name(&doc.name) {
                return Err(M4Error::new(
                    "m4.request/unsupported-path",
                    format!("{} is not a plain .at file name", doc.name),
                ));
            }
            if !names.insert(doc.name.as_str()) {
                return Err(M4Error::new(
                    "m4.request/duplicate-file",
                    format!("duplicate document name {}", doc.name),
                ));
            }
            if doc.version < 1 {
                return Err(M4Error::new(
                    "m4.request/bad-version-number",
                    format!("{} has invalid version {}", doc.name, doc.version),
                ));
            }
            if doc.epoch < 1 {
                return Err(M4Error::new(
                    "m4.request/bad-epoch",
                    format!("{} has invalid epoch {}", doc.name, doc.epoch),
                ));
            }
            if doc.content.len() > MAX_FILE_BYTES {
                return Err(M4Error::new(
                    "m4.request/file-too-large",
                    format!("{} is too large", doc.name),
                ));
            }
            total += doc.content.len();
            if total > MAX_TOTAL_BYTES {
                return Err(M4Error::new(
                    "m4.request/too-large",
                    "total size limit exceeded",
                ));
            }
        }
        if !names.contains(self.entry.as_str()) {
            return Err(M4Error::new(
                "m4.request/missing-entry",
                format!("entry {} is not in the snapshot", self.entry),
            ));
        }
        Ok(())
    }
}

/// Escape one protocol field (`\\`, `\t`, `\n`, `\r`).
fn push_escaped(out: &mut Vec<u8>, bytes: &[u8]) {
    for &b in bytes {
        match b {
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            _ => out.push(b),
        }
    }
}

fn push_record(out: &mut Vec<u8>, fields: &[&[u8]]) {
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            out.push(b'\t');
        }
        push_escaped(out, field);
    }
    out.push(b'\n');
}

#[derive(Debug, Clone)]
pub struct M4Request {
    pub id: String,
    pub snapshot: ProjectSnapshot,
    pub frame: Vec<u8>,
}

impl M4Request {
    pub fn encode(id: String, snapshot: ProjectSnapshot) -> Result<Self, M4Error> {
        if !is_token(&id) {
            return Err(M4Error::new(
                "m4.request/bad-request-id",
                "the request id is not a protocol token",
            ));
        }
        snapshot.validate_for_request()?;
        if snapshot.docs.first().map(|doc| doc.name.as_str()) != Some(snapshot.entry.as_str()) {
            return Err(M4Error::new(
                "m4.request/missing-entry",
                "the entry document must be first in the request inventory",
            ));
        }

        let mut body = Vec::new();
        push_record(
            &mut body,
            &[b"version", REQUEST_VERSION.to_string().as_bytes()],
        );
        push_record(&mut body, &[b"request", id.as_bytes()]);
        push_record(&mut body, &[b"package", snapshot.package.as_bytes()]);
        push_record(&mut body, &[b"entry", snapshot.entry.as_bytes()]);
        push_record(&mut body, &[b"config", snapshot.config.as_bytes()]);
        push_record(&mut body, &[b"frontend", snapshot.frontend.as_bytes()]);
        let count = snapshot.docs.len().to_string();
        push_record(&mut body, &[b"files", count.as_bytes()]);
        for doc in &snapshot.docs {
            let version = doc.version.to_string();
            let epoch = doc.epoch.to_string();
            push_record(
                &mut body,
                &[
                    b"file",
                    doc.name.as_bytes(),
                    version.as_bytes(),
                    epoch.as_bytes(),
                    doc.content.as_bytes(),
                ],
            );
        }
        if body.len() > MAX_FRAME_BYTES {
            return Err(M4Error::new(
                "m4.request/frame-too-large",
                format!(
                    "request body is {} bytes; the frame limit is {MAX_FRAME_BYTES}",
                    body.len()
                ),
            ));
        }
        let mut frame = format!("{PROTOCOL} request {}\n", body.len()).into_bytes();
        frame.extend_from_slice(&body);
        Ok(M4Request {
            id,
            snapshot,
            frame,
        })
    }
}

// ---------------------------------------------------------------------------
// Cancellation flag and process execution
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct CancelFlag {
    cancelled: AtomicBool,
    notify: Notify,
}

impl CancelFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.notify.notify_one();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub async fn cancelled(&self) {
        if self.is_cancelled() {
            return;
        }
        self.notify.notified().await;
    }
}

#[derive(Debug)]
pub enum M4Run {
    Finished {
        stdout: Vec<u8>,
        stderr: String,
        exit: Option<i32>,
        elapsed: Duration,
    },
    Cancelled,
    Timeout,
    ConfigInvalid(M4Error),
    SpawnFailed(String),
    IoFailed(String),
    CleanupFailed(String),
}

struct SnapCleanup {
    path: PathBuf,
    armed: bool,
}

impl SnapCleanup {
    fn new(path: PathBuf) -> Self {
        SnapCleanup { path, armed: true }
    }

    async fn cleanup(&mut self) -> Option<String> {
        match tokio::fs::remove_dir_all(&self.path).await {
            Ok(()) => {
                self.armed = false;
                None
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                self.armed = false;
                None
            }
            Err(err) => {
                self.armed = false;
                Some(format!(
                    "cannot remove private snapshot root {}: {err}",
                    self.path.display()
                ))
            }
        }
    }
}

impl Drop for SnapCleanup {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

static SNAP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn default_snap_base() -> PathBuf {
    if let Ok(value) = std::env::var("AUTO_PLAN_ARTIFACTS") {
        if !value.is_empty() {
            return PathBuf::from(value);
        }
    }
    std::env::temp_dir()
}

async fn read_limited<R: AsyncReadExt + Unpin>(
    mut reader: R,
    limit: usize,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = reader
            .read(&mut chunk)
            .await
            .map_err(|err| format!("read failed: {err}"))?;
        if n == 0 {
            break;
        }
        if out.len().saturating_add(n) > limit {
            return Err(format!("output exceeds {limit} bytes"));
        }
        out.extend_from_slice(&chunk[..n]);
    }
    Ok(out)
}

/// Run one isolated `m4-project-check check` process for one encoded request.
/// The private snapshot base is created per request and removed on every
/// path, including cancellation/timeout after the child is killed and reaped.
pub async fn execute_tool(
    config: &M4Config,
    request: &M4Request,
    cancel: Arc<CancelFlag>,
) -> M4Run {
    execute_tool_with_timeout(config, request, cancel, config.timeout).await
}

/// Same as [`execute_tool`] with an explicit deadline (production uses
/// `config.timeout`; negative tests inject a short deadline).
pub async fn execute_tool_with_timeout(
    config: &M4Config,
    request: &M4Request,
    cancel: Arc<CancelFlag>,
    timeout: Duration,
) -> M4Run {
    if let Err(err) = config.validate_runtime() {
        return M4Run::ConfigInvalid(err);
    }
    let base = config.snap_root.clone().unwrap_or_else(default_snap_base);
    if let Err(err) = tokio::fs::create_dir_all(&base).await {
        return M4Run::IoFailed(format!(
            "m4.snapshot/create-failed: cannot create {}: {err}",
            base.display()
        ));
    }
    let private_root = base.join(format!(
        "auto-lsp-m4-{}-{}",
        std::process::id(),
        SNAP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    if let Err(err) = tokio::fs::create_dir_all(&private_root).await {
        return M4Run::IoFailed(format!(
            "m4.snapshot/create-failed: cannot create {}: {err}",
            private_root.display()
        ));
    }
    let mut cleanup = SnapCleanup::new(private_root.clone());
    let result = run_child(config, &private_root, request, cancel, timeout).await;
    if let Some(err) = cleanup.cleanup().await {
        return M4Run::CleanupFailed(err);
    }
    result
}

enum WaitOutcome {
    Exited(std::process::ExitStatus),
    Cancelled,
    Timeout,
    WaitFailed(String),
}

async fn run_child(
    config: &M4Config,
    private_root: &Path,
    request: &M4Request,
    cancel: Arc<CancelFlag>,
    timeout: Duration,
) -> M4Run {
    let started = Instant::now();
    let mut command = Command::new(&config.tool);
    command
        .arg("check")
        .arg("--frontend")
        .arg(&config.frontend)
        .arg("--snap-root")
        .arg(private_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(err) => {
            return M4Run::SpawnFailed(format!("cannot spawn {}: {err}", config.tool.display()))
        }
    };

    let Some(stdin) = child.stdin.take() else {
        let _ = child.kill().await;
        return M4Run::SpawnFailed("child stdin was not piped".to_string());
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill().await;
        return M4Run::SpawnFailed("child stdout was not piped".to_string());
    };
    let Some(stderr) = child.stderr.take() else {
        let _ = child.kill().await;
        return M4Run::SpawnFailed("child stderr was not piped".to_string());
    };

    let request_bytes = request.frame.clone();
    let write_task = tokio::spawn(async move {
        let mut stdin = stdin;
        // The tool may reject before reading stdin (e.g. missing frontend),
        // so a broken pipe here is not by itself a result.
        let _ = stdin.write_all(&request_bytes).await;
        let _ = stdin.shutdown().await;
    });
    let stdout_task =
        tokio::spawn(
            async move { read_limited(stdout, MAX_FRAME_BYTES.saturating_add(4096)).await },
        );
    let stderr_task =
        tokio::spawn(async move { read_limited(stderr, 1024 * 1024).await.unwrap_or_default() });

    let deadline = tokio::time::Instant::now() + timeout;
    let outcome = tokio::select! {
        biased;
        _ = cancel.cancelled() => {
            let _ = child.kill().await;
            WaitOutcome::Cancelled
        }
        _ = tokio::time::sleep_until(deadline) => {
            let _ = child.kill().await;
            WaitOutcome::Timeout
        }
        waited = child.wait() => match waited {
            Ok(status) => WaitOutcome::Exited(status),
            Err(err) => {
                let _ = child.kill().await;
                WaitOutcome::WaitFailed(format!("wait failed: {err}"))
            }
        }
    };

    let _ = write_task.await;
    let stdout_result = match stdout_task.await {
        Ok(result) => result,
        Err(err) => Err(format!("stdout reader task failed: {err}")),
    };
    let stderr_bytes = stderr_task.await.unwrap_or_default();

    match outcome {
        WaitOutcome::Cancelled => M4Run::Cancelled,
        WaitOutcome::Timeout => M4Run::Timeout,
        WaitOutcome::WaitFailed(message) => M4Run::IoFailed(message),
        WaitOutcome::Exited(status) => {
            let stdout = match stdout_result {
                Ok(bytes) => bytes,
                Err(err) => return M4Run::IoFailed(format!("stdout: {err}")),
            };
            M4Run::Finished {
                stdout,
                stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
                exit: status.code(),
                elapsed: started.elapsed(),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// M4PC/1 response framing and payload decoding
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameStatus {
    Ok,
    Failed,
    Rejected,
}

impl FrameStatus {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "ok" => Some(FrameStatus::Ok),
            "failed" => Some(FrameStatus::Failed),
            "rejected" => Some(FrameStatus::Rejected),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            FrameStatus::Ok => "ok",
            FrameStatus::Failed => "failed",
            FrameStatus::Rejected => "rejected",
        }
    }

    pub fn exit_code(self) -> i32 {
        match self {
            FrameStatus::Ok => 0,
            FrameStatus::Rejected => 2,
            FrameStatus::Failed => 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    Exit,
    NoHeader,
    BadHeader,
    Truncated,
    DigestMismatch,
    BadTrailer,
    Unreadable,
    Io(String),
}

impl Transport {
    pub fn code(&self) -> String {
        match self {
            Transport::Exit => "exit-mismatch".to_string(),
            Transport::NoHeader => "no-header".to_string(),
            Transport::BadHeader => "bad-header".to_string(),
            Transport::Truncated => "truncated".to_string(),
            Transport::DigestMismatch => "digest-mismatch".to_string(),
            Transport::BadTrailer => "bad-trailer".to_string(),
            Transport::Unreadable => "unreadable".to_string(),
            Transport::Io(detail) => format!("io: {detail}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AffectDoc {
    pub index: u64,
    pub name: String,
    pub version: i64,
    pub epoch: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocatedDiagnostic {
    pub index: u64,
    pub stage: String,
    pub code: String,
    pub file: String,
    pub start: u64,
    pub end: u64,
    pub class: i64,
    pub decl: Option<(String, u64, u64)>,
    pub slice: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnlocatedDiagnostic {
    pub index: u64,
    pub stage: String,
    pub code: String,
    pub file: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payload {
    pub id: String,
    pub package: String,
    pub entry: String,
    pub config: String,
    pub frontend: String,
    pub documents: String,
    pub snapshot: String,
    pub status: String,
    pub outcome: String,
    pub files: usize,
    pub affects: Vec<AffectDoc>,
    pub located: Vec<LocatedDiagnostic>,
    pub unlocated: Vec<UnlocatedDiagnostic>,
    pub elapsed_ms: Option<u64>,
}

fn unescape_field(bytes: &[u8]) -> Result<Vec<u8>, Transport> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'\\' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        let next = *bytes.get(i + 1).ok_or(Transport::Unreadable)?;
        out.push(match next {
            b'\\' => b'\\',
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            _ => return Err(Transport::Unreadable),
        });
        i += 2;
    }
    Ok(out)
}

fn parse_record(line: &[u8]) -> Result<Vec<Vec<u8>>, Transport> {
    let mut fields = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < line.len() {
        match line[i] {
            b'\\' => {
                if i + 1 >= line.len() {
                    return Err(Transport::Unreadable);
                }
                i += 2;
            }
            b'\t' => {
                fields.push(unescape_field(&line[start..i])?);
                start = i + 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    fields.push(unescape_field(&line[start..])?);
    Ok(fields)
}

fn field_str(fields: &[Vec<u8>], index: usize) -> Result<String, Transport> {
    let bytes = fields.get(index).ok_or(Transport::Unreadable)?;
    String::from_utf8(bytes.clone()).map_err(|_| Transport::Unreadable)
}

fn field_u64(fields: &[Vec<u8>], index: usize) -> Result<u64, Transport> {
    let raw = field_str(fields, index)?;
    if raw.is_empty() || raw.len() > 18 || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Transport::Unreadable);
    }
    raw.parse::<u64>().map_err(|_| Transport::Unreadable)
}

fn field_i64(fields: &[Vec<u8>], index: usize) -> Result<i64, Transport> {
    let value = field_u64(fields, index)?;
    i64::try_from(value).map_err(|_| Transport::Unreadable)
}

fn parse_range(text: &str) -> Result<(u64, u64), Transport> {
    let (start, end) = text.split_once("..").ok_or(Transport::Unreadable)?;
    let parse = |part: &str| -> Result<u64, Transport> {
        if part.is_empty() || part.len() > 18 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Transport::Unreadable);
        }
        part.parse::<u64>().map_err(|_| Transport::Unreadable)
    };
    let start = parse(start)?;
    let end = parse(end)?;
    if start > end {
        return Err(Transport::Unreadable);
    }
    Ok((start, end))
}

fn decode_payload(body: &[u8]) -> Result<Payload, Transport> {
    let mut lines = body.split(|&b| b == b'\n');
    let magic = lines.next().ok_or(Transport::Unreadable)?;
    if magic != b"M4PC-AUTO/1" {
        return Err(Transport::Unreadable);
    }

    let mut single: BTreeMap<String, String> = BTreeMap::new();
    let mut frontend_value: Option<String> = None;
    let mut files_count: Option<usize> = None;
    let mut diagnostics_count: Option<usize> = None;
    let mut affects: Vec<AffectDoc> = Vec::new();
    let mut located: Vec<LocatedDiagnostic> = Vec::new();
    let mut unlocated: Vec<UnlocatedDiagnostic> = Vec::new();
    let mut next_diag_index: u64 = 0;
    let mut elapsed_ms: Option<u64> = None;

    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields = parse_record(line)?;
        if fields.len() < 2 {
            return Err(Transport::Unreadable);
        }
        let key = field_str(&fields, 0)?;
        match key.as_str() {
            "request" | "package" | "entry" | "config" | "documents" | "snapshot" | "status"
            | "outcome" => {
                if fields.len() != 2 || single.insert(key.clone(), field_str(&fields, 1)?).is_some()
                {
                    return Err(Transport::Unreadable);
                }
            }
            "frontend" => {
                if fields.len() != 2 {
                    return Err(Transport::Unreadable);
                }
                let value = field_str(&fields, 1)?;
                if let Some(previous) = &frontend_value {
                    if previous != &value {
                        return Err(Transport::Unreadable);
                    }
                } else {
                    frontend_value = Some(value);
                }
            }
            "files" => {
                if fields.len() != 2 || files_count.is_some() {
                    return Err(Transport::Unreadable);
                }
                let count = field_i64(&fields, 1)?;
                if count < 1 {
                    return Err(Transport::Unreadable);
                }
                files_count = Some(usize::try_from(count).map_err(|_| Transport::Unreadable)?);
            }
            "diagnostics" => {
                if fields.len() != 2 || diagnostics_count.is_some() {
                    return Err(Transport::Unreadable);
                }
                let count = field_i64(&fields, 1)?;
                if count < 0 {
                    return Err(Transport::Unreadable);
                }
                diagnostics_count =
                    Some(usize::try_from(count).map_err(|_| Transport::Unreadable)?);
            }
            "affect" => {
                if fields.len() != 5 {
                    return Err(Transport::Unreadable);
                }
                let index = field_u64(&fields, 1)?;
                if index != affects.len() as u64 {
                    return Err(Transport::Unreadable);
                }
                let name = field_str(&fields, 2)?;
                if !is_plain_file_name(&name) {
                    return Err(Transport::Unreadable);
                }
                let version = field_i64(&fields, 3)?;
                let epoch = field_i64(&fields, 4)?;
                if version < 1 || epoch < 1 {
                    return Err(Transport::Unreadable);
                }
                affects.push(AffectDoc {
                    index,
                    name,
                    version,
                    epoch,
                });
            }
            "diag" => {
                if fields.len() != 10 {
                    return Err(Transport::Unreadable);
                }
                let index = field_u64(&fields, 1)?;
                if index != next_diag_index {
                    return Err(Transport::Unreadable);
                }
                next_diag_index += 1;
                let stage = field_str(&fields, 2)?;
                let code = field_str(&fields, 3)?;
                let file = field_str(&fields, 4)?;
                if !is_token(&stage) || !is_token(&code) || !is_plain_file_name(&file) {
                    return Err(Transport::Unreadable);
                }
                let (start, end) = parse_range(&field_str(&fields, 5)?)?;
                let class = field_i64(&fields, 6)?;
                if class < 0 {
                    return Err(Transport::Unreadable);
                }
                let decl_kind = field_str(&fields, 7)?;
                let decl_range = field_str(&fields, 8)?;
                let decl = if decl_kind == "-" {
                    if decl_range != "-..-" {
                        return Err(Transport::Unreadable);
                    }
                    None
                } else {
                    if !is_token(&decl_kind) {
                        return Err(Transport::Unreadable);
                    }
                    let (ds, de) = parse_range(&decl_range)?;
                    Some((decl_kind, ds, de))
                };
                let slice = field_str(&fields, 9)?;
                located.push(LocatedDiagnostic {
                    index,
                    stage,
                    code,
                    file,
                    start,
                    end,
                    class,
                    decl,
                    slice,
                });
            }
            "unloc" => {
                if fields.len() != 6 {
                    return Err(Transport::Unreadable);
                }
                let index = field_u64(&fields, 1)?;
                if index != next_diag_index {
                    return Err(Transport::Unreadable);
                }
                next_diag_index += 1;
                let stage = field_str(&fields, 2)?;
                let code = field_str(&fields, 3)?;
                let reason = field_str(&fields, 4)?;
                let file = field_str(&fields, 5)?;
                if !is_token(&stage) || !is_token(&code) || !is_token(&reason) {
                    return Err(Transport::Unreadable);
                }
                if file != "?" && !is_plain_file_name(&file) {
                    return Err(Transport::Unreadable);
                }
                unlocated.push(UnlocatedDiagnostic {
                    index,
                    stage,
                    code,
                    file,
                    reason,
                });
            }
            "tool-sources" => {
                if fields.len() != 2 {
                    return Err(Transport::Unreadable);
                }
                let _ = field_str(&fields, 1)?;
            }
            "snapshot-dir" => {
                if fields.len() != 2 {
                    return Err(Transport::Unreadable);
                }
                let _ = field_str(&fields, 1)?;
            }
            "elapsed-ms" => {
                if fields.len() != 2 || elapsed_ms.is_some() {
                    return Err(Transport::Unreadable);
                }
                elapsed_ms = Some(field_u64(&fields, 1)?);
            }
            _ => return Err(Transport::Unreadable),
        }
    }

    let get = |name: &str| -> Result<String, Transport> {
        single.get(name).cloned().ok_or(Transport::Unreadable)
    };
    let id = get("request")?;
    let package = get("package")?;
    let entry = get("entry")?;
    let config = get("config")?;
    let documents = get("documents")?;
    let snapshot = get("snapshot")?;
    let status = get("status")?;
    let outcome = get("outcome")?;
    let frontend = frontend_value.ok_or(Transport::Unreadable)?;
    let files = files_count.ok_or(Transport::Unreadable)?;
    let diagnostics = diagnostics_count.ok_or(Transport::Unreadable)?;

    if !is_token(&id)
        || !is_token(&package)
        || !is_token(&config)
        || !is_plain_file_name(&entry)
        || !is_hex64(&frontend)
        || !is_hex64(&documents)
        || !is_hex64(&snapshot)
        || outcome.is_empty()
    {
        return Err(Transport::Unreadable);
    }
    if files != affects.len() || diagnostics != located.len() + unlocated.len() {
        return Err(Transport::Unreadable);
    }
    if affects.is_empty() {
        return Err(Transport::Unreadable);
    }
    match status.as_str() {
        "publish" if diagnostics == 0 => {}
        "diagnostics" if diagnostics > 0 => {}
        _ => return Err(Transport::Unreadable),
    }

    Ok(Payload {
        id,
        package,
        entry,
        config,
        frontend,
        documents,
        snapshot,
        status,
        outcome,
        files,
        affects,
        located,
        unlocated,
        elapsed_ms,
    })
}

/// Decode one complete `M4PC/1` response frame: exact header, announced payload
/// length + blake3 digest, exact trailer, and no bytes after the trailer.
/// For non-`ok` frames the payload is intentionally not interpreted as a result.
pub fn decode_frame(stdout: &[u8]) -> Result<(FrameStatus, String, Option<Payload>), Transport> {
    let nl = stdout
        .iter()
        .take(256)
        .position(|&b| b == b'\n')
        .ok_or(Transport::NoHeader)?;
    let header = std::str::from_utf8(&stdout[..nl]).map_err(|_| Transport::BadHeader)?;
    let fields: Vec<&str> = header.split(' ').collect();
    if fields.len() != 5 || fields[0] != PROTOCOL || !is_hex64(fields[4]) {
        return Err(Transport::BadHeader);
    }
    let status = FrameStatus::parse(fields[1]).ok_or(Transport::BadHeader)?;
    let code = fields[2].to_string();
    if code.is_empty() {
        return Err(Transport::BadHeader);
    }
    let length: usize = fields[3].parse().map_err(|_| Transport::BadHeader)?;
    if length > MAX_FRAME_BYTES {
        return Err(Transport::Truncated);
    }
    let body_start = nl + 1;
    let end = body_start.checked_add(length).ok_or(Transport::Truncated)?;
    let body = stdout.get(body_start..end).ok_or(Transport::Truncated)?;
    let digest = blake3::hash(body).to_hex().to_string();
    if digest != fields[4] {
        return Err(Transport::DigestMismatch);
    }
    let trailer = format!("{PROTOCOL} end {}\n", &fields[4][..16]);
    if &stdout[end..] != trailer.as_bytes() {
        return Err(Transport::BadTrailer);
    }
    if status != FrameStatus::Ok {
        return Ok((status, code, None));
    }
    let payload = decode_payload(body).map_err(|_| Transport::Unreadable)?;
    Ok((status, code, Some(payload)))
}

// ---------------------------------------------------------------------------
// Delivery validation and publication projection
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct M4Publication {
    pub uri: String,
    pub version: i32,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct M4Unlocated {
    pub uri: String,
    pub file: String,
    pub stage: String,
    pub code: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct M4Applied {
    pub publications: Vec<M4Publication>,
    pub unlocated: Vec<M4Unlocated>,
    pub outcome: String,
    pub elapsed_ms: Option<u64>,
}

#[derive(Debug, Clone)]
pub enum M4Admission {
    Applied(M4Applied),
    StaleEntry,
    DocumentsChanged,
    PackageChanged,
    ConfigChanged,
    FrontendChanged,
    Cancelled,
    ToolFailed { status: FrameStatus, code: String },
    Transport(Transport),
    Invalid(String),
}

fn validate_byte_range(text: &str, start: u64, end: u64) -> Result<(usize, usize), String> {
    if start > end {
        return Err("inverted range".to_string());
    }
    let start = usize::try_from(start).map_err(|_| "start overflow".to_string())?;
    let end = usize::try_from(end).map_err(|_| "end overflow".to_string())?;
    if end > text.len() {
        return Err("range past EOF".to_string());
    }
    if !text.is_char_boundary(start) || !text.is_char_boundary(end) {
        return Err("range cuts a scalar boundary".to_string());
    }
    Ok((start, end))
}

/// Convert a validated original-byte range to LSP UTF-16 positions. Handles
/// CRLF and lone CR line endings, non-BMP scalars (2 UTF-16 units) and the
/// legal empty range at EOF.
pub fn byte_range_to_lsp(text: &str, start: usize, end: usize) -> Range {
    Range {
        start: position_at(text, start),
        end: position_at(text, end),
    }
}

fn position_at(text: &str, offset: usize) -> Position {
    let mut line = 0u32;
    let mut character = 0u32;
    let mut chars = text.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if index >= offset {
            break;
        }
        match ch {
            '\r' => {
                if let Some(&(next_index, '\n')) = chars.peek() {
                    if next_index < offset {
                        chars.next();
                    }
                }
                line += 1;
                character = 0;
            }
            '\n' => {
                line += 1;
                character = 0;
            }
            _ => character += ch.len_utf16() as u32,
        }
    }
    Position { line, character }
}

/// Admit one tool run against the request it answers and the live project.
///
/// `current` is the snapshot built from the documents/root/config expected at
/// delivery time; `current_frontend_actual` is the identity read from disk at
/// delivery time. Only a complete `ok` frame whose identity, document set,
/// versions, epochs, contents, package, config, frontend and diagnostic ranges
/// all match the live state yields publications. Nothing is published or
/// cleared for any other outcome.
pub fn admit_delivery(
    request: &M4Request,
    stdout: &[u8],
    exit: Option<i32>,
    cancelled: bool,
    current: Result<&ProjectSnapshot, &M4Error>,
    current_frontend_actual: Option<&str>,
) -> M4Admission {
    if cancelled {
        return M4Admission::Cancelled;
    }
    let (status, code, payload) = match decode_frame(stdout) {
        Ok(frame) => frame,
        Err(transport) => return M4Admission::Transport(transport),
    };
    if exit != Some(status.exit_code()) {
        return M4Admission::Transport(Transport::Exit);
    }
    if status != FrameStatus::Ok {
        return M4Admission::ToolFailed { status, code };
    }
    let payload = match payload {
        Some(payload) => payload,
        None => return M4Admission::Invalid("payload-missing".to_string()),
    };

    if payload.id != request.id {
        return M4Admission::Invalid("payload-request".to_string());
    }
    if payload.entry != request.snapshot.entry {
        return M4Admission::Invalid("payload-entry".to_string());
    }

    let current = match current {
        Ok(current) => current,
        Err(_) => return M4Admission::DocumentsChanged,
    };

    if payload.affects.len() != current.docs.len() {
        return M4Admission::DocumentsChanged;
    }
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for affect in &payload.affects {
        if !seen.insert(affect.name.as_str()) {
            return M4Admission::DocumentsChanged;
        }
        let Some(doc) = current.docs.iter().find(|doc| doc.name == affect.name) else {
            return M4Admission::DocumentsChanged;
        };
        if doc.version != affect.version || doc.epoch != affect.epoch {
            return if doc.name == current.entry {
                M4Admission::StaleEntry
            } else {
                M4Admission::DocumentsChanged
            };
        }
    }

    // Versions/epochs can be equal while an in-memory content changed (for
    // example a same-version didChange); the full snapshot comparison is the
    // content gate required before publishing.
    if current.docs != request.snapshot.docs
        || current.entry != request.snapshot.entry
        || current.entry_uri != request.snapshot.entry_uri
    {
        let request_entry = request
            .snapshot
            .docs
            .iter()
            .find(|doc| doc.name == request.snapshot.entry);
        let current_entry = current.docs.iter().find(|doc| doc.name == current.entry);
        return match (request_entry, current_entry) {
            (Some(request_entry), Some(current_entry)) if request_entry != current_entry => {
                M4Admission::StaleEntry
            }
            _ => M4Admission::DocumentsChanged,
        };
    }

    if current.package != request.snapshot.package || payload.package != current.package {
        return M4Admission::PackageChanged;
    }
    if current.config != request.snapshot.config || payload.config != current.config {
        return M4Admission::ConfigChanged;
    }
    if current.frontend != request.snapshot.frontend
        || payload.frontend != current.frontend
        || current_frontend_actual != Some(current.frontend.as_str())
    {
        return M4Admission::FrontendChanged;
    }

    let mut located_by_uri: BTreeMap<String, Vec<Diagnostic>> = current
        .docs
        .iter()
        .map(|doc| (doc.uri.clone(), Vec::new()))
        .collect();
    let mut unlocated_by_uri: BTreeMap<String, Vec<M4Unlocated>> = BTreeMap::new();

    for located in &payload.located {
        let Some(doc) = current.docs.iter().find(|doc| doc.name == located.file) else {
            return M4Admission::Invalid("unattributable-diagnostic".to_string());
        };
        let (start, end) = match validate_byte_range(&doc.content, located.start, located.end) {
            Ok(range) => range,
            Err(reason) => return M4Admission::Invalid(format!("payload-range: {reason}")),
        };
        if doc.content.get(start..end) != Some(located.slice.as_str()) {
            return M4Admission::Invalid("payload-slice".to_string());
        }
        if let Some((kind, decl_start, decl_end)) = &located.decl {
            if kind.is_empty() || validate_byte_range(&doc.content, *decl_start, *decl_end).is_err()
            {
                return M4Admission::Invalid("payload-decl".to_string());
            }
        }
        let range = byte_range_to_lsp(&doc.content, start, end);
        let message = if located.slice.is_empty() {
            located.code.clone()
        } else {
            format!("{}: {}", located.code, located.slice)
        };
        let diagnostic = Diagnostic {
            range,
            severity: Some(DiagnosticSeverity::ERROR),
            code: Some(NumberOrString::String(located.code.clone())),
            code_description: None,
            source: Some(DIAGNOSTIC_SOURCE.to_string()),
            message,
            related_information: None,
            tags: None,
            data: None,
        };
        if let Some(list) = located_by_uri.get_mut(&doc.uri) {
            list.push(diagnostic);
        }
    }

    for unlocated in &payload.unlocated {
        let Some(doc) = current.docs.iter().find(|doc| doc.name == unlocated.file) else {
            return M4Admission::Invalid("unattributable-diagnostic".to_string());
        };
        unlocated_by_uri
            .entry(doc.uri.clone())
            .or_default()
            .push(M4Unlocated {
                uri: doc.uri.clone(),
                file: unlocated.file.clone(),
                stage: unlocated.stage.clone(),
                code: unlocated.code.clone(),
                reason: unlocated.reason.clone(),
            });
    }

    let mut publications = Vec::with_capacity(current.docs.len());
    for doc in &current.docs {
        let diagnostics = located_by_uri.remove(&doc.uri).unwrap_or_default();
        let version = i32::try_from(doc.version).unwrap_or(i32::MAX);
        if !diagnostics.is_empty() {
            publications.push(M4Publication {
                uri: doc.uri.clone(),
                version,
                diagnostics,
            });
        } else if !unlocated_by_uri.contains_key(&doc.uri) {
            // Confirmed zero diagnostics: clear this affected document.
            publications.push(M4Publication {
                uri: doc.uri.clone(),
                version,
                diagnostics: Vec::new(),
            });
        }
        // An unlocated-only document is neither given a fabricated position
        // nor confirmed clean, so its previous publication is left untouched.
    }

    let unlocated = unlocated_by_uri
        .into_values()
        .flatten()
        .collect::<Vec<M4Unlocated>>();

    M4Admission::Applied(M4Applied {
        publications,
        unlocated,
        outcome: payload.outcome,
        elapsed_ms: payload.elapsed_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64 as TestCounter, Ordering as TestOrdering};

    const MAIN_GOOD: &str = "use ws.util.hello\nfn main() int { return hello() }\n";
    const UTIL_GOOD: &str = "pub fn hello() int { return 1 }\n";
    const UTIL_BAD: &str = "pub fn hello() int { return nosuch }\n";
    const UTIL_CJK: &str = "// 中文 😀\r\npub fn hello() int { return nosuch }\r\n";

    static TEST_COUNTER: TestCounter = TestCounter::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "ui-289-m4-{tag}-{}-{}",
                std::process::id(),
                TEST_COUNTER.fetch_add(1, TestOrdering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            TempDir { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn file_uri(path: &Path) -> String {
        url::Url::from_file_path(path)
            .unwrap_or_else(|_| panic!("file URI for {}", path.display()))
            .to_string()
    }

    fn doc_for(
        root: &Path,
        name: &str,
        version: i32,
        epoch: u64,
        content: &str,
    ) -> DocumentSnapshot {
        DocumentSnapshot {
            uri: file_uri(&root.join(name)),
            version,
            generation: epoch,
            open_epoch: epoch,
            content: content.to_string(),
        }
    }

    fn identity(ch: char) -> String {
        std::iter::repeat_n(ch, 64).collect()
    }

    fn fixture_docs(tag: &str) -> (TempDir, PathBuf, Vec<DocumentSnapshot>) {
        let temp = TempDir::new(tag);
        let root = temp.path().join("ws");
        fs::create_dir_all(&root).expect("create ws root");
        let docs = vec![
            doc_for(&root, "main.at", 1, 1, MAIN_GOOD),
            doc_for(&root, "util.at", 2, 1, UTIL_BAD),
        ];
        (temp, root, docs)
    }

    fn snapshot_for(
        docs: &[DocumentSnapshot],
        root: &Path,
        entry: &str,
        config: &str,
        frontend: &str,
    ) -> ProjectSnapshot {
        ProjectSnapshot::from_documents(docs, Some(root), entry, config, frontend)
            .expect("project snapshot")
    }

    fn request_for(docs: &[DocumentSnapshot], root: &Path, frontend: &str) -> M4Request {
        let entry_uri = docs[0].uri.clone();
        let snapshot = snapshot_for(docs, root, &entry_uri, "rules-v1", frontend);
        M4Request::encode("req-1".to_string(), snapshot).expect("encode request")
    }

    fn escaped_field(text: &str) -> String {
        let mut out = Vec::new();
        push_escaped(&mut out, text.as_bytes());
        String::from_utf8(out).expect("escaped field is UTF-8")
    }

    #[allow(clippy::too_many_arguments)]
    fn payload_text(
        request: &M4Request,
        status: &str,
        located: &[(&str, &str, u64, u64, &str)],
        unlocated: &[(&str, &str, &str, &str)],
    ) -> String {
        let snap = &request.snapshot;
        let mut out = String::from("M4PC-AUTO/1\n");
        out.push_str(&format!("request\t{}\n", request.id));
        out.push_str(&format!("package\t{}\n", snap.package));
        out.push_str(&format!("entry\t{}\n", snap.entry));
        out.push_str(&format!("config\t{}\n", snap.config));
        out.push_str(&format!("frontend\t{}\n", snap.frontend));
        out.push_str(&format!("documents\t{}\n", identity('1')));
        out.push_str(&format!("snapshot\t{}\n", identity('2')));
        out.push_str(&format!("status\t{status}\n"));
        let outcome = if status == "publish" {
            "PUBLISH clean"
        } else {
            "CHECK bind -11 1"
        };
        out.push_str(&format!("outcome\t{outcome}\n"));
        out.push_str(&format!("files\t{}\n", snap.docs.len()));
        for (index, doc) in snap.docs.iter().enumerate() {
            out.push_str(&format!(
                "affect\t{}\t{}\t{}\t{}\n",
                index, doc.name, doc.version, doc.epoch
            ));
        }
        let total = located.len() + unlocated.len();
        out.push_str(&format!("diagnostics\t{total}\n"));
        let mut index = 0u64;
        for (file, code, start, end, slice) in located {
            out.push_str(&format!(
                "diag\t{}\tordinary\t{}\t{}\t{}..{}\t0\t-\t-..-\t{}\n",
                index,
                code,
                file,
                start,
                end,
                escaped_field(slice)
            ));
            index += 1;
        }
        for (file, stage, code, reason) in unlocated {
            out.push_str(&format!(
                "unloc\t{}\t{}\t{}\t{}\t{}\n",
                index, stage, code, reason, file
            ));
            index += 1;
        }
        out.push_str(&format!("tool-sources\t{}\n", identity('3')));
        out.push_str(&format!("frontend\t{}\n", snap.frontend));
        out.push_str("elapsed-ms\t12\nsnapshot-dir\tremoved\n");
        out
    }

    fn frame_bytes(status: FrameStatus, code: &str, payload: Option<&[u8]>) -> Vec<u8> {
        let payload = payload.unwrap_or(b"");
        let digest = blake3::hash(payload).to_hex().to_string();
        let mut out = format!(
            "{PROTOCOL} {} {} {} {}\n",
            status.name(),
            code,
            payload.len(),
            digest
        )
        .into_bytes();
        out.extend_from_slice(payload);
        out.extend_from_slice(format!("{PROTOCOL} end {}\n", &digest[..16]).as_bytes());
        out
    }

    fn mock_ok_frame(
        request: &M4Request,
        status: &str,
        located: &[(&str, &str, u64, u64, &str)],
        unlocated: &[(&str, &str, &str, &str)],
    ) -> Vec<u8> {
        let payload = payload_text(request, status, located, unlocated);
        frame_bytes(FrameStatus::Ok, status, Some(payload.as_bytes()))
    }

    fn clean_frame(request: &M4Request) -> Vec<u8> {
        mock_ok_frame(request, "publish", &[], &[])
    }

    fn expect_applied(admission: M4Admission) -> M4Applied {
        match admission {
            M4Admission::Applied(applied) => applied,
            other => panic!("expected Applied, got {other:?}"),
        }
    }

    fn utf16_position_oracle(text: &str, offset: usize) -> (u32, u32) {
        let bytes = text.as_bytes();
        let mut line = 0u32;
        let mut character = 0u32;
        let mut i = 0usize;
        while i < offset {
            if bytes[i] == b'\r' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\n' && i + 2 <= offset {
                    i += 2;
                } else {
                    i += 1;
                }
                line += 1;
                character = 0;
            } else if bytes[i] == b'\n' {
                i += 1;
                line += 1;
                character = 0;
            } else {
                let ch = text[i..].chars().next().expect("coherent UTF-8");
                i += ch.len_utf8();
                character += ch.len_utf16() as u32;
            }
        }
        (line, character)
    }

    #[test]
    fn request_encoding_matches_m4pc1_and_escapes_free_text() {
        let (temp, root, docs) = fixture_docs("encode");
        let _keep = temp;
        let request = request_for(&docs, &root, &identity('a'));
        let header_end = request
            .frame
            .iter()
            .position(|&b| b == b'\n')
            .expect("frame header");
        let header = std::str::from_utf8(&request.frame[..header_end]).expect("header text");
        let body = &request.frame[header_end + 1..];
        assert_eq!(header, format!("{PROTOCOL} request {}", body.len()));
        let body_text = std::str::from_utf8(body).expect("body UTF-8");
        assert!(body_text.starts_with("version\t1\nrequest\treq-1\npackage\tws\nentry\tmain.at\n"));
        assert!(body_text.contains("config\trules-v1\n"));
        assert!(body_text.contains(&format!("frontend\t{}\n", identity('a'))));
        assert!(body_text.contains("files\t2\n"));
        assert!(body_text.contains(
            "file\tmain.at\t1\t1\tuse ws.util.hello\\nfn main() int { return hello() }\\n\n"
        ));
        assert!(
            body_text.contains("file\tutil.at\t2\t1\tpub fn hello() int { return nosuch }\\n\n")
        );

        // Explicit escaping of every protocol special byte in one field.
        let temp = TempDir::new("escape");
        let root = temp.path().join("ws");
        fs::create_dir_all(&root).unwrap();
        let tricky = "a\tb\nc\rd\\e\n";
        let docs = vec![doc_for(&root, "main.at", 1, 1, tricky)];
        let request = request_for(&docs, &root, &identity('a'));
        let body = std::str::from_utf8(
            &request.frame[request.frame.iter().position(|&b| b == b'\n').unwrap() + 1..],
        )
        .unwrap();
        assert!(body.contains("file\tmain.at\t1\t1\ta\\tb\\nc\\rd\\\\e\\n\n"));
    }

    #[test]
    fn snapshot_rejects_unsupported_paths_duplicates_and_limits() {
        let temp = TempDir::new("reject");
        let root = temp.path().join("ws");
        fs::create_dir_all(&root).unwrap();
        let frontend = identity('a');
        let entry_doc = doc_for(&root, "main.at", 1, 1, MAIN_GOOD);

        let nested = doc_for(&root.join("sub"), "util.at", 1, 1, UTIL_GOOD);
        let err = ProjectSnapshot::from_documents(
            &[entry_doc.clone(), nested],
            Some(&root),
            &entry_doc.uri,
            "rules-v1",
            &frontend,
        )
        .unwrap_err();
        assert_eq!(err.code, "m4.request/unsupported-path");

        let other_root = temp.path().join("other");
        fs::create_dir_all(&other_root).unwrap();
        let outside = doc_for(&other_root, "util.at", 1, 1, UTIL_GOOD);
        let err = ProjectSnapshot::from_documents(
            &[entry_doc.clone(), outside],
            Some(&root),
            &entry_doc.uri,
            "rules-v1",
            &frontend,
        )
        .unwrap_err();
        assert_eq!(err.code, "m4.request/cross-project");

        let mut duplicate = doc_for(&root, "main.at", 1, 1, UTIL_GOOD);
        duplicate.uri = format!("file://{}/ws/main%2Eat", temp.path().display());
        let err = ProjectSnapshot::from_documents(
            &[entry_doc.clone(), duplicate],
            Some(&root),
            &entry_doc.uri,
            "rules-v1",
            &frontend,
        )
        .unwrap_err();
        assert_eq!(err.code, "m4.request/duplicate-file");

        let mut bad_uri = doc_for(&root, "util.at", 1, 1, UTIL_GOOD);
        bad_uri.uri = "untitled:util.at".to_string();
        let err = ProjectSnapshot::from_documents(
            &[entry_doc.clone(), bad_uri],
            Some(&root),
            &entry_doc.uri,
            "rules-v1",
            &frontend,
        )
        .unwrap_err();
        assert_eq!(err.code, "m4.request/unsupported-uri");

        let bad_name_path = root.join("not.txt");
        let bad_name = DocumentSnapshot {
            uri: file_uri(&bad_name_path),
            version: 1,
            generation: 1,
            open_epoch: 1,
            content: UTIL_GOOD.to_string(),
        };
        let err = ProjectSnapshot::from_documents(
            &[entry_doc.clone(), bad_name],
            Some(&root),
            &entry_doc.uri,
            "rules-v1",
            &frontend,
        )
        .unwrap_err();
        assert_eq!(err.code, "m4.request/unsupported-path");

        let err = ProjectSnapshot::from_documents(
            &[entry_doc.clone()],
            None,
            &entry_doc.uri,
            "rules-v1",
            &frontend,
        )
        .unwrap_err();
        assert_eq!(err.code, "m4.request/no-workspace-root");

        let mut bad_version = doc_for(&root, "util.at", 0, 1, UTIL_GOOD);
        bad_version.version = 0;
        let err = ProjectSnapshot::from_documents(
            &[entry_doc.clone(), bad_version],
            Some(&root),
            &entry_doc.uri,
            "rules-v1",
            &frontend,
        )
        .unwrap_err();
        assert_eq!(err.code, "m4.request/bad-version-number");

        let too_big = doc_for(&root, "util.at", 1, 1, &"x".repeat(MAX_FILE_BYTES + 1));
        let err = ProjectSnapshot::from_documents(
            &[entry_doc.clone(), too_big],
            Some(&root),
            &entry_doc.uri,
            "rules-v1",
            &frontend,
        )
        .unwrap_err();
        assert_eq!(err.code, "m4.request/file-too-large");

        let mut many = vec![doc_for(&root, "d0.at", 1, 1, UTIL_GOOD)];
        for i in 1..MAX_FILES + 1 {
            many.push(doc_for(&root, &format!("d{i}.at"), 1, 1, UTIL_GOOD));
        }
        let err = ProjectSnapshot::from_documents(
            &many,
            Some(&root),
            &many[0].uri,
            "rules-v1",
            &frontend,
        )
        .unwrap_err();
        assert_eq!(err.code, "m4.request/bad-file-count");

        let mut huge = vec![doc_for(&root, "d0.at", 1, 1, &"x".repeat(MAX_FILE_BYTES))];
        for i in 1..9 {
            huge.push(doc_for(
                &root,
                &format!("d{i}.at"),
                1,
                1,
                &"x".repeat(MAX_FILE_BYTES),
            ));
        }
        let err = ProjectSnapshot::from_documents(
            &huge,
            Some(&root),
            &huge[0].uri,
            "rules-v1",
            &frontend,
        )
        .unwrap_err();
        assert_eq!(err.code, "m4.request/too-large");

        let err = ProjectSnapshot::from_documents(
            &[entry_doc.clone()],
            Some(&root),
            "file:///elsewhere/main.at",
            "rules-v1",
            &frontend,
        )
        .unwrap_err();
        assert_eq!(err.code, "m4.request/missing-entry");

        let err = ProjectSnapshot::from_documents(
            &[entry_doc],
            Some(&root),
            &file_uri(&root.join("main.at")),
            "bad\\config",
            &frontend,
        )
        .unwrap_err();
        assert_eq!(err.code, "m4.request/bad-config");

        // Request encoding bounds are checked independently of snapshot build.
        let mut request = request_for(&[doc_for(&root, "main.at", 1, 1, "x")], &root, &frontend);
        request.snapshot.config = "bad\\config".to_string();
        let err = M4Request::encode("req-2".to_string(), request.snapshot).unwrap_err();
        assert_eq!(err.code, "m4.request/bad-config");
    }

    #[test]
    fn config_runtime_validation_reports_missing_and_mismatched_parts() {
        let temp = TempDir::new("config");
        let frontend = temp.path().join("frontend");
        fs::create_dir_all(&frontend).unwrap();
        let identity_a = identity('a');
        fs::write(frontend.join("IDENTITY"), format!("{identity_a}\n")).unwrap();
        fs::write(frontend.join("MANIFEST"), "manifest").unwrap();
        fs::write(frontend.join("units.bin"), "units").unwrap();
        let tool = temp.path().join("tool");
        let base = temp.path().join("snaps");

        let config = M4Config {
            tool: tool.clone(),
            frontend: frontend.clone(),
            expected_identity: identity_a.clone(),
            config: "rules-v1".to_string(),
            snap_root: Some(base.clone()),
            timeout: DEFAULT_CHECK_TIMEOUT,
        };
        assert_eq!(
            config.validate_runtime().unwrap_err().code,
            "m4.config/tool-missing"
        );

        fs::write(&tool, "#!/bin/sh\n").unwrap();
        let mut mismatch = config.clone();
        mismatch.expected_identity = identity('b');
        assert_eq!(
            mismatch.validate_runtime().unwrap_err().code,
            "m4.config/frontend-identity-mismatch"
        );

        let mut missing_frontend = config.clone();
        missing_frontend.frontend = temp.path().join("no-frontend");
        assert_eq!(
            missing_frontend.validate_runtime().unwrap_err().code,
            "m4.config/frontend-missing"
        );

        fs::remove_file(frontend.join("MANIFEST")).unwrap();
        assert_eq!(
            config.validate_runtime().unwrap_err().code,
            "m4.config/frontend-missing"
        );
        fs::write(frontend.join("MANIFEST"), "manifest").unwrap();
        fs::remove_file(frontend.join("IDENTITY")).unwrap();
        assert_eq!(
            config.validate_runtime().unwrap_err().code,
            "m4.config/frontend-missing"
        );
        fs::write(frontend.join("IDENTITY"), "not-hex\n").unwrap();
        assert_eq!(
            config.validate_runtime().unwrap_err().code,
            "m4.config/frontend-identity-invalid"
        );
        fs::write(frontend.join("IDENTITY"), format!("{identity_a}\n")).unwrap();

        // Sanity: a fully valid configuration reaches the base creation point
        // without a runtime preflight failure.
        config.validate_runtime().expect("valid config");
    }

    #[test]
    fn byte_ranges_convert_to_utf16_positions_with_crlf_emoji_and_eof() {
        let text = UTIL_CJK;
        let start = text.find("nosuch").unwrap();
        let end = start + "nosuch".len();
        let range = byte_range_to_lsp(text, start, end);
        let (sl, sc) = utf16_position_oracle(text, start);
        let (el, ec) = utf16_position_oracle(text, end);
        assert_eq!((range.start.line, range.start.character), (sl, sc));
        assert_eq!((range.end.line, range.end.character), (el, ec));
        assert_eq!((sl, sc, el, ec), (1, 28, 1, 34));

        let emoji_line = "fn main() { let s = \"😀\"; let x = nosuch }";
        let start = emoji_line.find("nosuch").unwrap();
        let end = start + 6;
        let range = byte_range_to_lsp(emoji_line, start, end);
        let (sl, sc) = utf16_position_oracle(emoji_line, start);
        let (el, ec) = utf16_position_oracle(emoji_line, end);
        assert_eq!((range.start.line, range.start.character), (sl, sc));
        assert_eq!((range.end.line, range.end.character), (el, ec));
        assert_eq!(sc + 6, ec);

        let eof = "fn main() int { return 0 }";
        let range = byte_range_to_lsp(eof, eof.len(), eof.len());
        let (line, character) = utf16_position_oracle(eof, eof.len());
        assert_eq!(
            (
                range.start.line,
                range.start.character,
                range.end.line,
                range.end.character
            ),
            (line, character, line, character)
        );

        let crlf_eof = "fn main() int {}\r\n";
        let range = byte_range_to_lsp(crlf_eof, crlf_eof.len(), crlf_eof.len());
        assert_eq!((range.start.line, range.start.character), (1, 0));
    }

    #[test]
    fn frame_decoder_rejects_every_transport_fault_and_distinguishes_non_ok() {
        let (temp, root, docs) = fixture_docs("frames");
        let _keep = temp;
        let request = request_for(&docs, &root, &identity('a'));
        let good = clean_frame(&request);
        let (status, code, payload) = decode_frame(&good).expect("valid frame");
        assert_eq!(
            (status, code.as_str(), payload.is_some()),
            (FrameStatus::Ok, "publish", true)
        );

        assert_eq!(decode_frame(b"").unwrap_err(), Transport::NoHeader);
        assert_eq!(
            decode_frame(b"broken without newline").unwrap_err(),
            Transport::NoHeader
        );

        let newline = good.iter().position(|&b| b == b'\n').unwrap();
        let mut bad_header = good.clone();
        bad_header[0] = b'X';
        assert_eq!(decode_frame(&bad_header).unwrap_err(), Transport::BadHeader);

        let body_len_failure = &good[..newline + 1 + 5];
        assert!(matches!(
            decode_frame(body_len_failure).unwrap_err(),
            Transport::Truncated | Transport::DigestMismatch
        ));

        let mut digest_fault = good.clone();
        let body_start = newline + 1;
        digest_fault[body_start] ^= 0x01;
        assert_eq!(
            decode_frame(&digest_fault).unwrap_err(),
            Transport::DigestMismatch
        );

        let mut bad_trailer = good.clone();
        let last = bad_trailer.len() - 5;
        bad_trailer[last] = b'X';
        assert_eq!(
            decode_frame(&bad_trailer).unwrap_err(),
            Transport::BadTrailer
        );

        let mut trailing = good.clone();
        trailing.push(b'X');
        assert_eq!(decode_frame(&trailing).unwrap_err(), Transport::BadTrailer);

        let failed = frame_bytes(
            FrameStatus::Failed,
            "check-error",
            Some(b"failure\tcheck-error\n"),
        );
        assert_eq!(
            decode_frame(&failed).unwrap(),
            (FrameStatus::Failed, "check-error".to_string(), None)
        );
        let rejected = frame_bytes(FrameStatus::Rejected, "bad-name", None);
        assert_eq!(
            decode_frame(&rejected).unwrap(),
            (FrameStatus::Rejected, "bad-name".to_string(), None)
        );
    }

    #[test]
    fn admission_publishes_located_diagnostics_and_clears_only_confirmed_clean_docs() {
        let (temp, root, docs) = fixture_docs("applied");
        let _keep = temp;
        let request = request_for(&docs, &root, &identity('a'));
        let util = &request.snapshot.docs[1];
        assert_eq!(util.name, "util.at");
        let start = util.content.find("nosuch").unwrap() as u64;
        let end = start + 6;
        let frame = mock_ok_frame(
            &request,
            "diagnostics",
            &[("util.at", "bind.unresolved", start, end, "nosuch")],
            &[],
        );
        let admission = admit_delivery(
            &request,
            &frame,
            Some(0),
            false,
            Ok(&request.snapshot),
            Some(&identity('a')),
        );
        let applied = expect_applied(admission);
        assert_eq!(applied.publications.len(), 2);
        let main_pub = applied
            .publications
            .iter()
            .find(|p| p.uri.ends_with("/main.at"))
            .expect("main publication");
        assert!(main_pub.diagnostics.is_empty());
        assert_eq!(main_pub.version, 1);
        let util_pub = applied
            .publications
            .iter()
            .find(|p| p.uri.ends_with("/util.at"))
            .expect("util publication");
        assert_eq!(util_pub.version, 2);
        assert_eq!(util_pub.diagnostics.len(), 1);
        let diagnostic = &util_pub.diagnostics[0];
        assert_eq!(diagnostic.source.as_deref(), Some("aace"));
        assert_eq!(
            diagnostic.code,
            Some(NumberOrString::String("bind.unresolved".to_string()))
        );
        assert_eq!(
            (
                diagnostic.range.start.line,
                diagnostic.range.start.character
            ),
            (0, 28)
        );
        assert_eq!(
            (diagnostic.range.end.line, diagnostic.range.end.character),
            (0, 34)
        );
        assert!(diagnostic.message.contains("nosuch"));
        assert!(applied.unlocated.is_empty());

        // UTF-16 / CRLF / emoji position through the same admission path.
        let temp = TempDir::new("applied-cjk");
        let root = temp.path().join("ws");
        fs::create_dir_all(&root).unwrap();
        let cjk_docs = vec![
            doc_for(&root, "main.at", 1, 1, MAIN_GOOD),
            doc_for(&root, "util.at", 2, 1, UTIL_CJK),
        ];
        let cjk_request = request_for(&cjk_docs, &root, &identity('a'));
        let start = UTIL_CJK.find("nosuch").unwrap() as u64;
        let end = start + 6;
        let frame = mock_ok_frame(
            &cjk_request,
            "diagnostics",
            &[("util.at", "bind.unresolved", start, end, "nosuch")],
            &[],
        );
        let applied = expect_applied(admit_delivery(
            &cjk_request,
            &frame,
            Some(0),
            false,
            Ok(&cjk_request.snapshot),
            Some(&identity('a')),
        ));
        let diagnostic = &applied
            .publications
            .iter()
            .find(|p| p.uri.ends_with("/util.at"))
            .unwrap()
            .diagnostics[0];
        assert_eq!(
            (
                diagnostic.range.start.line,
                diagnostic.range.start.character,
                diagnostic.range.end.line,
                diagnostic.range.end.character
            ),
            (1, 28, 1, 34)
        );

        // A repaired project is an empty publish that clears every affected
        // document.
        let applied = expect_applied(admit_delivery(
            &request,
            &clean_frame(&request),
            Some(0),
            false,
            Ok(&request.snapshot),
            Some(&identity('a')),
        ));
        assert_eq!(applied.publications.len(), 2);
        assert!(applied
            .publications
            .iter()
            .all(|p| p.diagnostics.is_empty()));

        // EOF empty range stays located, with an empty slice.
        let temp = TempDir::new("applied-eof");
        let root = temp.path().join("ws");
        fs::create_dir_all(&root).unwrap();
        let bad = "fn main() int { let s = f\"abc ${1 + 2\" }";
        let eof_docs = vec![doc_for(&root, "main.at", 1, 1, bad)];
        let eof_request = request_for(&eof_docs, &root, &identity('a'));
        let len = bad.len() as u64;
        let frame = mock_ok_frame(
            &eof_request,
            "diagnostics",
            &[("main.at", "source.fstr-syntax", len, len, "")],
            &[],
        );
        let applied = expect_applied(admit_delivery(
            &eof_request,
            &frame,
            Some(0),
            false,
            Ok(&eof_request.snapshot),
            Some(&identity('a')),
        ));
        let diagnostic = &applied.publications[0].diagnostics[0];
        let (line, character) = utf16_position_oracle(bad, bad.len());
        assert_eq!(
            (
                diagnostic.range.start.line,
                diagnostic.range.start.character,
                diagnostic.range.end.line,
                diagnostic.range.end.character
            ),
            (line, character, line, character)
        );

        // Unlocated-only document: its reason is preserved, it gets no
        // fabricated position and is not cleared; a clean sibling still clears.
        let frame = mock_ok_frame(
            &request,
            "diagnostics",
            &[],
            &[("util.at", "ordinary", "bind.unresolved", "OWNER-MISMATCH")],
        );
        let applied = expect_applied(admit_delivery(
            &request,
            &frame,
            Some(0),
            false,
            Ok(&request.snapshot),
            Some(&identity('a')),
        ));
        assert_eq!(applied.publications.len(), 1);
        assert!(applied.publications[0].uri.ends_with("/main.at"));
        assert!(applied.publications[0].diagnostics.is_empty());
        assert_eq!(applied.unlocated.len(), 1);
        assert_eq!(applied.unlocated[0].file, "util.at");
        assert_eq!(applied.unlocated[0].reason, "OWNER-MISMATCH");
        assert_eq!(applied.unlocated[0].code, "bind.unresolved");
    }

    #[test]
    fn admission_rejects_stale_identity_changes_and_cancel() {
        let (temp, root, docs) = fixture_docs("stale");
        let _keep = temp;
        let request = request_for(&docs, &root, &identity('a'));
        let frame = clean_frame(&request);

        // Cancellation is checked before frame decoding.
        assert!(matches!(
            admit_delivery(
                &request,
                b"garbage",
                None,
                true,
                Ok(&request.snapshot),
                Some(&identity('a')),
            ),
            M4Admission::Cancelled
        ));

        // Exit code must agree with a well-formed non-ok frame.
        let failed = frame_bytes(FrameStatus::Failed, "check-error", None);
        let admitted = admit_delivery(
            &request,
            &failed,
            Some(3),
            false,
            Ok(&request.snapshot),
            Some(&identity('a')),
        );
        match admitted {
            M4Admission::ToolFailed { status, code } => {
                assert_eq!(status, FrameStatus::Failed);
                assert_eq!(code, "check-error");
            }
            other => panic!("expected ToolFailed, got {other:?}"),
        }
        let rejected = frame_bytes(FrameStatus::Rejected, "frontend-unknown", None);
        match admit_delivery(
            &request,
            &rejected,
            Some(2),
            false,
            Ok(&request.snapshot),
            Some(&identity('a')),
        ) {
            M4Admission::ToolFailed { status, code } => {
                assert_eq!(status, FrameStatus::Rejected);
                assert_eq!(code, "frontend-unknown");
            }
            other => panic!("expected ToolFailed rejected, got {other:?}"),
        }
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(3),
                false,
                Ok(&request.snapshot),
                Some(&identity('a')),
            ),
            M4Admission::Transport(Transport::Exit)
        ));

        // Entry version moved => StaleEntry.
        let mut current = request.snapshot.clone();
        current.docs[0].version = 2;
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(0),
                false,
                Ok(&current),
                Some(&identity('a')),
            ),
            M4Admission::StaleEntry
        ));

        // Dependency version moved => DocumentsChanged.
        let mut current = request.snapshot.clone();
        current.docs[1].version = 3;
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(0),
                false,
                Ok(&current),
                Some(&identity('a')),
            ),
            M4Admission::DocumentsChanged
        ));

        // Same version/epoch but changed content still refuses; entry content
        // uses StaleEntry, dependency content uses DocumentsChanged.
        let mut current = request.snapshot.clone();
        current.docs[1].content = UTIL_GOOD.to_string();
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(0),
                false,
                Ok(&current),
                Some(&identity('a')),
            ),
            M4Admission::DocumentsChanged
        ));
        let mut current = request.snapshot.clone();
        current.docs[0].content.push_str("// changed\n");
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(0),
                false,
                Ok(&current),
                Some(&identity('a')),
            ),
            M4Admission::StaleEntry
        ));

        // Closed/extra doc sets => DocumentsChanged.
        let mut current = request.snapshot.clone();
        current.docs.truncate(1);
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(0),
                false,
                Ok(&current),
                Some(&identity('a')),
            ),
            M4Admission::DocumentsChanged
        ));
        let mut current = request.snapshot.clone();
        current.docs.push(ProjectDoc {
            uri: "file:///ws/extra.at".to_string(),
            name: "extra.at".to_string(),
            version: 1,
            epoch: 1,
            content: UTIL_GOOD.to_string(),
        });
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(0),
                false,
                Ok(&current),
                Some(&identity('a')),
            ),
            M4Admission::DocumentsChanged
        ));

        // Same version AND content after a reopen: only the open epoch moved.
        // Dependency epoch change => DocumentsChanged; entry epoch change =>
        // StaleEntry.
        let mut current = request.snapshot.clone();
        current.docs[1].epoch = 2;
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(0),
                false,
                Ok(&current),
                Some(&identity('a')),
            ),
            M4Admission::DocumentsChanged
        ));
        let mut current = request.snapshot.clone();
        current.docs[0].epoch = 2;
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(0),
                false,
                Ok(&current),
                Some(&identity('a')),
            ),
            M4Admission::StaleEntry
        ));

        // Config, package and frontend changes are named refusals.
        let mut current = request.snapshot.clone();
        current.config = "rules-v2".to_string();
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(0),
                false,
                Ok(&current),
                Some(&identity('a')),
            ),
            M4Admission::ConfigChanged
        ));
        let mut current = request.snapshot.clone();
        current.package = "other".to_string();
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(0),
                false,
                Ok(&current),
                Some(&identity('a')),
            ),
            M4Admission::PackageChanged
        ));
        let mut current = request.snapshot.clone();
        current.frontend = identity('b');
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(0),
                false,
                Ok(&current),
                Some(&identity('a')),
            ),
            M4Admission::FrontendChanged
        ));
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(0),
                false,
                Ok(&request.snapshot),
                Some(&identity('b')),
            ),
            M4Admission::FrontendChanged
        ));

        // Current snapshot cannot be built (entry absent) => refuse.
        let build_error = M4Error::new("m4.request/missing-entry", "gone");
        assert!(matches!(
            admit_delivery(
                &request,
                &frame,
                Some(0),
                false,
                Err(&build_error),
                Some(&identity('a')),
            ),
            M4Admission::DocumentsChanged
        ));
    }

    #[test]
    fn admission_rejects_forged_ranges_slices_files_and_bad_frames() {
        let (temp, root, docs) = fixture_docs("forged");
        let _keep = temp;
        let request = request_for(&docs, &root, &identity('a'));

        let util = &request.snapshot.docs[1].content;
        let start = util.find("nosuch").unwrap() as u64;
        let end = start + 6;

        let wrong_slice = mock_ok_frame(
            &request,
            "diagnostics",
            &[("util.at", "bind.unresolved", start, end, "wrong")],
            &[],
        );
        assert!(matches!(
            admit_delivery(
                &request,
                &wrong_slice,
                Some(0),
                false,
                Ok(&request.snapshot),
                Some(&identity('a')),
            ),
            M4Admission::Invalid(ref detail) if detail == "payload-slice"
        ));

        let past_eof = mock_ok_frame(
            &request,
            "diagnostics",
            &[("util.at", "bind.unresolved", 0, 9999, "nosuch")],
            &[],
        );
        assert!(matches!(
            admit_delivery(
                &request,
                &past_eof,
                Some(0),
                false,
                Ok(&request.snapshot),
                Some(&identity('a')),
            ),
            M4Admission::Invalid(ref detail) if detail.starts_with("payload-range")
        ));

        // Range cutting the emoji scalar in UTIL_CJK.
        let temp = TempDir::new("forged-cjk");
        let root = temp.path().join("ws");
        fs::create_dir_all(&root).unwrap();
        let cjk_docs = vec![
            doc_for(&root, "main.at", 1, 1, MAIN_GOOD),
            doc_for(&root, "util.at", 2, 1, UTIL_CJK),
        ];
        let cjk_request = request_for(&cjk_docs, &root, &identity('a'));
        let utf8_probe = mock_ok_frame(
            &cjk_request,
            "diagnostics",
            &[("util.at", "bind.unresolved", 11, 13, "x")],
            &[],
        );
        assert!(matches!(
            admit_delivery(
                &cjk_request,
                &utf8_probe,
                Some(0),
                false,
                Ok(&cjk_request.snapshot),
                Some(&identity('a')),
            ),
            M4Admission::Invalid(ref detail) if detail.starts_with("payload-range")
        ));

        let unknown_file = mock_ok_frame(
            &request,
            "diagnostics",
            &[("other.at", "bind.unresolved", 0, 0, "x")],
            &[],
        );
        assert!(matches!(
            admit_delivery(
                &request,
                &unknown_file,
                Some(0),
                false,
                Ok(&request.snapshot),
                Some(&identity('a')),
            ),
            M4Admission::Invalid(ref detail) if detail == "unattributable-diagnostic"
        ));

        let unknown_unloc = mock_ok_frame(
            &request,
            "diagnostics",
            &[],
            &[("?", "ordinary", "bind.unresolved", "UNKNOWN-FILE")],
        );
        assert!(matches!(
            admit_delivery(
                &request,
                &unknown_unloc,
                Some(0),
                false,
                Ok(&request.snapshot),
                Some(&identity('a')),
            ),
            M4Admission::Invalid(ref detail) if detail == "unattributable-diagnostic"
        ));

        // A corrupt frame through admission is a transport refusal.
        let mut corrupt = clean_frame(&request);
        let nl = corrupt.iter().position(|&b| b == b'\n').unwrap();
        corrupt[nl + 1] ^= 0xff;
        assert!(matches!(
            admit_delivery(
                &request,
                &corrupt,
                Some(0),
                false,
                Ok(&request.snapshot),
                Some(&identity('a')),
            ),
            M4Admission::Transport(Transport::DigestMismatch)
        ));
    }

    #[cfg(unix)]
    fn fake_config(temp: &TempDir, tool_script: &str) -> (M4Config, M4Request, PathBuf) {
        use std::os::unix::fs::PermissionsExt;

        let frontend = temp.path().join("frontend");
        fs::create_dir_all(&frontend).unwrap();
        let identity_a = identity('a');
        fs::write(frontend.join("IDENTITY"), format!("{identity_a}\n")).unwrap();
        fs::write(frontend.join("MANIFEST"), "manifest").unwrap();
        fs::write(frontend.join("units.bin"), "units").unwrap();
        let tool = temp.path().join("fake-m4-project-check");
        fs::write(&tool, tool_script).unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        let base = temp.path().join("snaps");
        let config = M4Config {
            tool,
            frontend,
            expected_identity: identity_a.clone(),
            config: "rules-v1".to_string(),
            snap_root: Some(base.clone()),
            timeout: DEFAULT_CHECK_TIMEOUT,
        };
        let root = temp.path().join("ws");
        fs::create_dir_all(&root).unwrap();
        let docs = vec![doc_for(&root, "main.at", 1, 1, MAIN_GOOD)];
        let request = request_for(&docs, &root, &identity_a);
        (config, request, base)
    }

    #[cfg(unix)]
    fn process_alive(pid: u32) -> bool {
        std::process::Command::new("kill")
            .arg("-0")
            .arg(pid.to_string())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn execute_tool_cancel_kills_reaps_and_removes_private_snapshot() {
        let temp = TempDir::new("cancel");
        let pid_file = temp.path().join("pid");
        let script = format!(
            "#!/bin/sh\necho $$ > \"{}\"\nexec sleep 30\n",
            pid_file.display()
        );
        let (config, request, base) = fake_config(&temp, &script);
        let cancel = Arc::new(CancelFlag::new());
        let cancel_task = cancel.clone();
        let config_task = config.clone();
        let request_task = request.clone();
        let handle = tokio::spawn(async move {
            execute_tool_with_timeout(
                &config_task,
                &request_task,
                cancel_task,
                Duration::from_secs(5),
            )
            .await
        });
        let mut pid = None;
        for _ in 0..200 {
            if let Ok(text) = fs::read_to_string(&pid_file) {
                if let Ok(value) = text.trim().parse::<u32>() {
                    pid = Some(value);
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let pid = pid.expect("fake tool recorded its pid");
        cancel.cancel();
        let result = tokio::time::timeout(Duration::from_secs(2), handle)
            .await
            .expect("cancel returns promptly")
            .expect("worker joined");
        assert!(matches!(result, M4Run::Cancelled), "result: {result:?}");
        assert!(!process_alive(pid), "child pid {pid} was reaped");
        let entries: Vec<_> = fs::read_dir(&base)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert!(
            entries.is_empty(),
            "private snapshot root left behind: {entries:?}"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn execute_tool_timeout_kills_reaps_and_removes_private_snapshot() {
        let temp = TempDir::new("timeout");
        let pid_file = temp.path().join("pid");
        let script = format!(
            "#!/bin/sh\necho $$ > \"{}\"\nexec sleep 30\n",
            pid_file.display()
        );
        let (config, request, base) = fake_config(&temp, &script);
        let started = Instant::now();
        let result = execute_tool_with_timeout(
            &config,
            &request,
            Arc::new(CancelFlag::new()),
            Duration::from_millis(500),
        )
        .await;
        let elapsed = started.elapsed();
        assert!(matches!(result, M4Run::Timeout), "result: {result:?}");
        assert!(elapsed < Duration::from_secs(3), "timeout took {elapsed:?}");
        let pid: u32 = fs::read_to_string(&pid_file)
            .expect("fake tool pid file")
            .trim()
            .parse()
            .unwrap();
        assert!(!process_alive(pid), "child pid {pid} was reaped");
        let entries: Vec<_> = fs::read_dir(&base)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert!(
            entries.is_empty(),
            "private snapshot root left behind: {entries:?}"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn execute_tool_spawn_failure_still_removes_private_snapshot_and_reports() {
        let temp = TempDir::new("spawn");
        let (mut config, request, base) = fake_config(&temp, "#!/bin/sh\n");
        // Existing regular file without execute permission: preflight passes,
        // spawn fails with a named host error, and no snapshot remains.
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&config.tool, fs::Permissions::from_mode(0o644)).unwrap();
        config.expected_identity = identity('a');
        let result = execute_tool_with_timeout(
            &config,
            &request,
            Arc::new(CancelFlag::new()),
            Duration::from_secs(1),
        )
        .await;
        assert!(
            matches!(result, M4Run::SpawnFailed(_)),
            "expected SpawnFailed, got {result:?}"
        );
        let entries: Vec<_> = fs::read_dir(&base)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert!(
            entries.is_empty(),
            "private snapshot root left behind: {entries:?}"
        );
    }
}
