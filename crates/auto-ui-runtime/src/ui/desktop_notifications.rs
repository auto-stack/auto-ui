//! PLAN-121 (UX-05): Desktop Notification Center, ACS Task Summary & Reminders Engine.
//!
//! Single-source notification, ACS task summary, and external reminder inbox engine
//! shared by the AutoUI compiled desktop host (`DesktopHostState`) and AutoOS
//! product verification (`--ux05-op`).
//!
//! Core contracts (PLAN-121 §5, §7, AC-01..AC-05):
//! - **Authenticated ingestion**: ordinary ACE app `DesktopBus` uplinks are verified
//!   against registered live `(app_id, slot, generation)` instances and restricted to
//!   safe app verbs (`notify`, `log`); spoofed `system` / `urgent` or privileged verbs
//!   are rejected fail-closed with an audit entry.
//! - **Single-source store & atomic persistence**: `notifications.json` is written
//!   atomically (`tmp -> rename`) with prior `.bak.json` backup and `.corrupt.json`
//!   quarantine. `no_store` sources never hit disk, sensitive/OTP bodies are redacted
//!   before storage/logging/projection, and cleared watermarks prevent replay on restart.
//! - **Explicit read & snapshot-scoped clear/undo**: opening the notification center
//!   never clears unread; only body click or explicit mark-read advances read state.
//!   Filtered clear deletes only clearable (`Recent`) items in the active filtered
//!   snapshot (`Ongoing` and `ActionRequired` are preserved; new arrivals are untouched),
//!   and bounded undo merges by `(id, rev)` without reviving invalidated actions.
//! - **ACS task reconciliation**: keyed by `(provider_id, task_id)` so AutoGet and
//!   AutoMan with identical local IDs never collide; read-only by default unless an
//!   active scoped grant authorizes actions; timeout requery (never blind resend on
//!   lost receipt); terminal notification emitted once; clearing/closing never cancels.
//! - **External reminder consumption**: consumes provider trigger receipts keyed by
//!   `(provider_id, object_id, trigger_epoch_s, object_rev)` with zero local Shell
//!   timer fabrication; handles timezone/sleep catch-up deduplication and 0 false
//!   triggers after object deletion/expiry; undelivered schedulers stay `pending`.

use crate::ui::shell_projection::{NotesSnapshot, ShellEvent, ShellNote};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// Workspace-level Do-Not-Disturb preference (mirrors PLAN-120 `WorkspaceRecord.dnd_pref`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceDndPref {
    #[default]
    Default,
    Dnd,
    Priority,
}

impl WorkspaceDndPref {
    pub fn parse_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "dnd" => Self::Dnd,
            "priority" => Self::Priority,
            _ => Self::Default,
        }
    }
}

pub const NOTIFICATIONS_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_MAX_HISTORY_ITEMS: usize = 200;
pub const DEFAULT_MAX_HISTORY_AGE_SECS: u64 = 7 * 24 * 3600;
pub const DEFAULT_BANNER_TTL_MS: u64 = 5_000;
pub const DEFAULT_UNDO_WINDOW_SECS: u64 = 8;
pub const PANEL_EXPAND_MS: u64 = 170;
pub const PANEL_EXPAND_REDUCED_MS: u64 = 60;
pub const MAX_ACTIONS_PER_ITEM: usize = 2;

/// Notification grouping inside the panel (PLAN-121 §5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationGroup {
    Ongoing,
    ActionRequired,
    Recent,
}

impl NotificationGroup {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ongoing => "ongoing",
            Self::ActionRequired => "action_required",
            Self::Recent => "recent",
        }
    }

    pub fn is_clearable(&self) -> bool {
        matches!(self, Self::Recent)
    }
}

/// Visual severity kind (compatible with ShellNote `kind` wire strings).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationKind {
    Info,
    Success,
    Warning,
    Error,
    Urgent,
}

impl NotificationKind {
    pub fn parse_app_kind(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "info" | "" => Some(Self::Info),
            "success" | "ok" => Some(Self::Success),
            "warn" | "warning" => Some(Self::Warning),
            "error" | "err" => Some(Self::Error),
            "urgent" | "critical" => Some(Self::Urgent),
            _ => None,
        }
    }

    pub fn as_wire(&self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Error => "error",
            Self::Urgent => "urgent",
        }
    }
}

/// Registered live app instance credentials verified by the desktop host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSenderIdentity {
    pub app_id: String,
    pub slot: u64,
    pub generation: u64,
    pub workspace_id: usize,
    pub trusted_surface: bool,
}

/// Action button attached to a notification (max 2 per item).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationAction {
    pub id: String,
    pub label: String,
    pub valid: bool,
    pub grant_rev: u64,
}

/// Structured notification record in the single-source store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationItem {
    pub id: u64,
    pub rev: u64,
    pub group: NotificationGroup,
    pub kind: NotificationKind,
    pub title: String,
    pub msg: String,
    pub at: String,
    pub created_epoch_s: u64,
    pub source_app: String,
    pub source_slot: Option<u64>,
    pub source_gen: Option<u64>,
    pub workspace_id: usize,
    pub session_id: String,
    pub doc_ref: Option<String>,
    pub read: bool,
    pub no_store: bool,
    pub sensitive_redacted: bool,
    pub dedupe_key: Option<String>,
    pub actions: Vec<NotificationAction>,
    pub task_key: Option<AcsTaskKey>,
    pub reminder_key: Option<ReminderTriggerKey>,
}

/// Rejection audit record for spoofed / unauthorized uplinks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityAuditEntry {
    pub epoch_s: u64,
    pub claimed_source: String,
    pub slot: Option<u64>,
    pub reason: String,
    pub raw_verb: String,
}

/// Active banner toast state (max 1 expanded at a time).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveBanner {
    pub item_id: u64,
    pub title: String,
    pub msg: String,
    pub source_app: String,
    pub workspace_id: usize,
    pub remaining_ms: u64,
    pub paused: bool,
    pub redacted: bool,
}

/// Snapshot-scoped undo buffer for filtered clear.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoClearBuffer {
    pub token_id: u64,
    pub created_epoch_s: u64,
    pub expires_epoch_s: u64,
    pub removed_items: Vec<NotificationItem>,
}

/// Query filter for Notification Center view & filtered clear.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationFilter {
    pub source: Option<String>,
    pub workspace_id: Option<usize>,
    pub unread_only: bool,
    pub max_age_secs: Option<u64>,
}

impl NotificationFilter {
    pub fn matches(&self, item: &NotificationItem, now_epoch_s: u64) -> bool {
        if let Some(ref src) = self.source {
            if !src.is_empty() && item.source_app != *src {
                return false;
            }
        }
        if let Some(ws) = self.workspace_id {
            if item.workspace_id != ws {
                return false;
            }
        }
        if self.unread_only && item.read {
            return false;
        }
        if let Some(max_age) = self.max_age_secs {
            if now_epoch_s.saturating_sub(item.created_epoch_s) > max_age {
                return false;
            }
        }
        true
    }
}

/// Jump resolution when user clicks a notification body (AC-02).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum JumpResolution {
    FocusWindow {
        item_id: u64,
        app_id: String,
        workspace_id: usize,
        slot: u64,
        doc_ref: Option<String>,
    },
    LaunchApp {
        item_id: u64,
        app_id: String,
        workspace_id: usize,
        doc_ref: Option<String>,
    },
    MissingSource {
        item_id: u64,
        app_id: String,
        explanation: String,
        lookup_hint: String,
    },
}

/// Live window descriptor used to resolve notification jumps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveWindowRef {
    pub app_id: String,
    pub slot: u64,
    pub generation: u64,
    pub workspace_id: usize,
    pub doc_ref: Option<String>,
}

/// Privacy & Do-Not-Disturb host state (AC-05).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyDndState {
    pub locked: bool,
    pub screen_sharing: bool,
    pub fullscreen: bool,
    pub quiet_hours_active: bool,
    pub reduced_motion: bool,
    pub screen_reader_active: bool,
    pub banner_hovered: bool,
    pub banner_focused: bool,
    pub workspace_dnd: BTreeMap<usize, WorkspaceDndPref>,
    pub dnd_exceptions: BTreeSet<String>,
    pub suppressed_during_dnd: Vec<u64>,
    pub last_dnd_summary: Option<String>,
}

impl PrivacyDndState {
    pub fn is_redacted_surface(&self) -> bool {
        self.locked || self.screen_sharing
    }

    pub fn is_dnd_active(&self, workspace_id: usize) -> bool {
        let ws_dnd = self
            .workspace_dnd
            .get(&workspace_id)
            .copied()
            .unwrap_or(WorkspaceDndPref::Default);
        matches!(ws_dnd, WorkspaceDndPref::Dnd | WorkspaceDndPref::Priority)
            || self.quiet_hours_active
            || self.screen_sharing
            || self.fullscreen
    }

    pub fn allows_banner(
        &self,
        item_workspace: usize,
        current_workspace: usize,
        source_app: &str,
        kind: NotificationKind,
        trusted_surface: bool,
    ) -> bool {
        // Cross-workspace notifications are silent by default (PLAN-121 §5.3).
        if item_workspace != current_workspace
            && !(kind == NotificationKind::Urgent && trusted_surface)
        {
            return false;
        }
        if !self.is_dnd_active(current_workspace) {
            return true;
        }
        if kind == NotificationKind::Urgent && trusted_surface {
            return true;
        }
        let ws_dnd = self
            .workspace_dnd
            .get(&current_workspace)
            .copied()
            .unwrap_or(WorkspaceDndPref::Default);
        // F-02: Full `Dnd` strictly silences all non-urgent app banners (even if listed
        // in `dnd_exceptions`); `Priority` admits explicit exception sources.
        if ws_dnd == WorkspaceDndPref::Dnd {
            return false;
        }
        if ws_dnd == WorkspaceDndPref::Priority {
            return self.dnd_exceptions.contains(source_app);
        }
        // Quiet hours / fullscreen / screen_sharing allow explicit exceptions.
        self.dnd_exceptions.contains(source_app)
    }

    pub fn banner_paused(&self) -> bool {
        self.banner_hovered || self.banner_focused || self.screen_reader_active
    }
}

// ---------------------------------------------------------------------------
// ACS Task Summary & Action Receipts (AC-03 / V-03)
// ---------------------------------------------------------------------------

/// Namespaced ACS task key: `(provider_id, task_id)` prevents AutoGet/AutoMan
/// collisions even when local task IDs match verbatim.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AcsTaskKey {
    pub provider_id: String,
    pub task_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcsTaskState {
    Queued,
    Running,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl AcsTaskState {
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    pub fn is_ongoing(&self) -> bool {
        matches!(self, Self::Queued | Self::Running | Self::Paused)
    }
}

/// Authorized action grant for a provider within a principal & service instance scope.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcsActionGrant {
    pub principal: String,
    pub provider_id: String,
    pub service_instance_id: String,
    pub allowed_actions: BTreeSet<String>,
    pub grant_rev: u64,
    pub expires_epoch_s: u64,
    pub requires_confirmation: bool,
}

/// Incoming ACS task summary snapshot/event from AutoGet or AutoMan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcsTaskEvent {
    pub provider_id: String,
    pub task_id: String,
    pub principal: String,
    pub service_instance_id: String,
    pub title: String,
    pub state: AcsTaskState,
    pub progress_pct: u8,
    pub event_seq: u64,
    pub workspace_id: usize,
    pub doc_ref: Option<String>,
    pub detail: String,
    pub epoch_s: u64,
}

/// Stored reconciled ACS task state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcsTaskRecord {
    pub key: AcsTaskKey,
    pub principal: String,
    pub service_instance_id: String,
    pub title: String,
    pub state: AcsTaskState,
    pub progress_pct: u8,
    pub last_seq: u64,
    pub terminal_notified: bool,
    pub notification_id: Option<u64>,
    pub workspace_id: usize,
    pub doc_ref: Option<String>,
    pub detail: String,
    pub pending_requery: Option<String>,
}

/// Outcome of attempting an ACS task control action (`pause`/`resume`/`retry`/`cancel`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum AcsActionResult {
    Accepted {
        request_id: String,
        provider_id: String,
        task_id: String,
        action: String,
    },
    PendingRequery {
        request_id: String,
        provider_id: String,
        task_id: String,
        reason: String,
    },
    ConfirmationRequired {
        provider_id: String,
        task_id: String,
        action: String,
    },
    Denied {
        provider_id: String,
        task_id: String,
        action: String,
        code: String,
    },
}

// ---------------------------------------------------------------------------
// External Reminders Inbox (AC-04 / V-04)
// ---------------------------------------------------------------------------

/// External reminder trigger deduplication key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ReminderTriggerKey {
    pub provider_id: String,
    pub object_id: String,
    pub trigger_epoch_s: u64,
    pub object_rev: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReminderProviderStatus {
    Delivered,
    PendingProvider,
}

/// External reminder trigger receipt emitted by `012-clock`, `016-calendar`, or `013-todo`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderTriggerReceipt {
    pub provider_id: String,
    pub object_id: String,
    pub object_rev: u64,
    pub trigger_epoch_s: u64,
    pub title: String,
    pub body: String,
    pub workspace_id: usize,
    pub doc_ref: Option<String>,
    pub timezone_offset_min: i32,
    pub wakeup_catchup: bool,
    pub object_deleted: bool,
    pub expired: bool,
    pub received_epoch_s: u64,
}

/// Forwarded reminder user intent (Shell never runs local timers).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderProviderIntent {
    pub provider_id: String,
    pub object_id: String,
    pub object_rev: u64,
    pub intent: String,
    pub new_trigger_epoch_s: Option<u64>,
}

// ---------------------------------------------------------------------------
// Persisted State Document (atomic `notifications.json`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationStateDoc {
    pub version: u32,
    pub revision: u64,
    pub next_id: u64,
    pub notes_enabled: bool,
    pub max_items: usize,
    pub max_age_secs: u64,
    pub items: Vec<NotificationItem>,
    pub cleared_watermarks: BTreeMap<String, u64>,
    pub no_store_sources: BTreeSet<String>,
    pub delivered_reminders: BTreeSet<ReminderTriggerKey>,
    pub deleted_reminder_objects: BTreeMap<(String, String), u64>,
    pub acs_terminal_notified: BTreeSet<AcsTaskKey>,
}

impl Default for NotificationStateDoc {
    fn default() -> Self {
        Self {
            version: NOTIFICATIONS_SCHEMA_VERSION,
            revision: 0,
            next_id: 1,
            notes_enabled: true,
            max_items: DEFAULT_MAX_HISTORY_ITEMS,
            max_age_secs: DEFAULT_MAX_HISTORY_AGE_SECS,
            items: Vec::new(),
            cleared_watermarks: BTreeMap::new(),
            no_store_sources: BTreeSet::new(),
            delivered_reminders: BTreeSet::new(),
            deleted_reminder_objects: BTreeMap::new(),
            acs_terminal_notified: BTreeSet::new(),
        }
    }
}

/// Sensitive / OTP redaction helper (runs BEFORE storage, logging, and projection).
pub fn redact_sensitive_text(input: &str) -> (String, bool) {
    let lower = input.to_ascii_lowercase();
    let has_secret_keyword = lower.contains("验证码")
        || lower.contains("动态码")
        || lower.contains("校验码")
        || lower.contains("otp")
        || lower.contains("passcode")
        || lower.contains("password")
        || lower.contains("密码")
        || lower.contains("bearer ")
        || lower.contains("token=")
        || lower.contains("secret=");

    if !has_secret_keyword {
        return (input.to_string(), false);
    }

    // Redact 4-8 digit codes and bearer/secret values while preserving non-sensitive context.
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut redacted = false;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let len = i - start;
            if (4..=8).contains(&len) {
                out.push_str("******");
                redacted = true;
            } else {
                for c in &chars[start..i] {
                    out.push(*c);
                }
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }

    // Also mask `Bearer <tok>` / `token=<val>` / `secret=<val>` / `password=<val>`.
    for prefix in ["Bearer ", "bearer ", "token=", "secret=", "password=", "密码:", "密码："] {
        if let Some(pos) = out.find(prefix) {
            let after = pos + prefix.len();
            let end = out[after..]
                .find(|c: char| c.is_whitespace() || c == ',' || c == ';' || c == '）' || c == ')')
                .map(|off| after + off)
                .unwrap_or(out.len());
            if end > after {
                out.replace_range(after..end, "[REDACTED]");
                redacted = true;
            }
        }
    }

    if !redacted {
        // Keyword present with non-digit payload: replace entire body to avoid leak.
        return ("[敏感内容已隐藏]".to_string(), true);
    }
    (out, true)
}

/// Allowed DesktopBus verbs from ordinary (non-privileged) ACE application windows.
pub fn is_allowed_app_bus_verb(record: &str) -> bool {
    let verb = record.split('\t').next().unwrap_or("").trim();
    matches!(verb, "notify" | "log")
}

/// Default persistence path for `notifications.json`.
pub fn default_notifications_path() -> PathBuf {
    if let Some(p) = std::env::var_os("AUTO_DESKTOP_NOTIFICATIONS_FILE") {
        let pb = PathBuf::from(p);
        if !pb.as_os_str().is_empty() {
            return pb;
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_STATE_HOME") {
        let pb = PathBuf::from(xdg);
        if !pb.as_os_str().is_empty() {
            return pb.join("auto-os").join("notifications.json");
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("state")
            .join("auto-os")
            .join("notifications.json");
    }
    PathBuf::from("notifications.json")
}

/// Format epoch seconds as compact local/UTC HH:MM for notification rows.
fn format_epoch_hm(epoch_s: u64) -> String {
    if epoch_s == 0 {
        return chrono::Local::now().format("%H:%M").to_string();
    }
    chrono::DateTime::from_timestamp(epoch_s as i64, 0)
        .map(|dt| dt.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_else(|| "00:00".to_string())
}

// ---------------------------------------------------------------------------
// NotificationCenterHost — Single-Source Engine
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct NotificationCenterHost {
    pub path: Option<PathBuf>,
    pub doc: NotificationStateDoc,
    pub privacy: PrivacyDndState,
    pub filter: NotificationFilter,
    pub active_banner: Option<ActiveBanner>,
    pub undo_buffer: Option<UndoClearBuffer>,
    pub next_undo_token: u64,
    pub security_audit: Vec<SecurityAuditEntry>,
    pub acs_tasks: BTreeMap<AcsTaskKey, AcsTaskRecord>,
    pub acs_grants: BTreeMap<(String, String), AcsActionGrant>,
    pub acs_active_instances: BTreeMap<String, String>,
    pub acs_cancel_invocations: u64,
    pub acs_requery_invocations: u64,
    pub acs_inflight_requests: BTreeMap<String, (AcsTaskKey, String)>,
    pub reminder_providers: BTreeMap<String, ReminderProviderStatus>,
    pub forwarded_reminder_intents: Vec<ReminderProviderIntent>,
    pub selected_index: usize,
    pub selected_action_slot: Option<usize>,
    pub last_jump_explanation: Option<String>,
    pub panel_notice: Option<String>,
    pub disabled_sources: BTreeSet<String>,
    pub disabled_actions: BTreeSet<String>,
}

impl Default for NotificationCenterHost {
    fn default() -> Self {
        Self::new_in_memory()
    }
}

impl NotificationCenterHost {
    pub fn new_in_memory() -> Self {
        let mut reminder_providers = BTreeMap::new();
        reminder_providers.insert("012-clock".into(), ReminderProviderStatus::PendingProvider);
        reminder_providers.insert(
            "016-calendar".into(),
            ReminderProviderStatus::PendingProvider,
        );
        reminder_providers.insert("013-todo".into(), ReminderProviderStatus::PendingProvider);
        Self {
            path: None,
            doc: NotificationStateDoc::default(),
            privacy: PrivacyDndState::default(),
            filter: NotificationFilter::default(),
            active_banner: None,
            undo_buffer: None,
            next_undo_token: 1,
            security_audit: Vec::new(),
            acs_tasks: BTreeMap::new(),
            acs_grants: BTreeMap::new(),
            acs_active_instances: BTreeMap::new(),
            acs_cancel_invocations: 0,
            acs_requery_invocations: 0,
            acs_inflight_requests: BTreeMap::new(),
            reminder_providers,
            forwarded_reminder_intents: Vec::new(),
            selected_index: 0,
            selected_action_slot: None,
            last_jump_explanation: None,
            panel_notice: None,
            disabled_sources: BTreeSet::new(),
            disabled_actions: BTreeSet::new(),
        }
    }

    /// Load persisted state from `path` (quarantining corrupt JSON to `.corrupt.json`).
    pub fn load_or_init(path: PathBuf) -> Self {
        let mut host = Self::new_in_memory();
        host.path = Some(path.clone());
        if !path.exists() {
            return host;
        }
        match std::fs::read_to_string(&path) {
            Ok(raw) => match serde_json::from_str::<NotificationStateDoc>(&raw) {
                Ok(mut doc) => {
                    // Strip any no_store items defensively if edited externally.
                    doc.items.retain(|it| !it.no_store);
                    // Enforce schema defaults if invalid.
                    if doc.max_items == 0 {
                        doc.max_items = DEFAULT_MAX_HISTORY_ITEMS;
                    }
                    if doc.max_age_secs == 0 {
                        doc.max_age_secs = DEFAULT_MAX_HISTORY_AGE_SECS;
                    }
                    if doc.next_id == 0 {
                        doc.next_id = doc.items.iter().map(|i| i.id).max().unwrap_or(0) + 1;
                    }
                    host.doc = doc;
                }
                Err(_) => {
                    let corrupt = path.with_extension("corrupt.json");
                    let _ = std::fs::rename(&path, &corrupt);
                }
            },
            Err(_) => {}
        }
        host
    }

    /// Atomic persist (`bak` backup -> `.tmp` -> rename) excluding `no_store` items.
    pub fn persist(&self) -> Result<(), String> {
        let Some(ref path) = self.path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("create_dir_all failed: {e}"))?;
            }
        }
        let mut persisted = self.doc.clone();
        persisted
            .items
            .retain(|it| !it.no_store && !self.doc.no_store_sources.contains(&it.source_app));
        // Double-check redaction before disk write.
        for it in &mut persisted.items {
            let (clean, red) = redact_sensitive_text(&it.msg);
            if red {
                it.msg = clean;
                it.sensitive_redacted = true;
            }
        }
        let json = serde_json::to_string_pretty(&persisted)
            .map_err(|e| format!("serialize failed: {e}"))?;
        if path.exists() {
            let bak = path.with_extension("bak.json");
            let _ = std::fs::copy(path, &bak);
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| format!("write tmp failed: {e}"))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("atomic rename failed: {e}"))?;
        Ok(())
    }

    pub fn revision(&self) -> u64 {
        self.doc.revision
    }

    pub fn unread_count(&self) -> u64 {
        self.doc.items.iter().filter(|i| !i.read).count() as u64
    }

    pub fn badge_text(&self) -> String {
        let u = self.unread_count();
        if u == 0 {
            String::new()
        } else if u > 9 {
            "9+".to_string()
        } else {
            u.to_string()
        }
    }

    pub fn panel_expand_ms(&self) -> u64 {
        if self.privacy.reduced_motion {
            PANEL_EXPAND_REDUCED_MS
        } else {
            PANEL_EXPAND_MS
        }
    }

    pub fn set_notes_enabled(&mut self, enabled: bool) {
        if self.doc.notes_enabled != enabled {
            self.doc.notes_enabled = enabled;
            self.doc.revision = self.doc.revision.saturating_add(1);
            let _ = self.persist();
        }
    }

    pub fn set_retention_limits(&mut self, max_items: usize, max_age_secs: u64) {
        self.doc.max_items = max_items.clamp(1, DEFAULT_MAX_HISTORY_ITEMS);
        self.doc.max_age_secs = max_age_secs.clamp(60, DEFAULT_MAX_HISTORY_AGE_SECS);
        self.doc.revision = self.doc.revision.saturating_add(1);
    }

    pub fn set_no_store_source(&mut self, source_app: &str, no_store: bool) {
        if no_store {
            self.doc.no_store_sources.insert(source_app.to_string());
        } else {
            self.doc.no_store_sources.remove(source_app);
        }
        self.doc.revision = self.doc.revision.saturating_add(1);
        let _ = self.persist();
    }

    pub fn set_workspace_dnd(&mut self, workspace_id: usize, pref: WorkspaceDndPref) {
        let was_dnd = self.privacy.is_dnd_active(workspace_id);
        self.privacy.workspace_dnd.insert(workspace_id, pref);
        let is_dnd = self.privacy.is_dnd_active(workspace_id);
        if was_dnd && !is_dnd {
            self.emit_dnd_exit_summary();
        }
        self.doc.revision = self.doc.revision.saturating_add(1);
    }

    pub fn set_privacy_flag(&mut self, flag: &str, on: bool, current_workspace: usize) {
        let was_dnd = self.privacy.is_dnd_active(current_workspace);
        match flag {
            "lock" | "locked" => self.privacy.locked = on,
            "share" | "screen_share" | "screen_sharing" | "sharing" => {
                self.privacy.screen_sharing = on
            }
            "fullscreen" => self.privacy.fullscreen = on,
            "quiet" | "quiet_hours" => self.privacy.quiet_hours_active = on,
            "reduced" | "reduced_motion" => self.privacy.reduced_motion = on,
            "screen_reader" => self.privacy.screen_reader_active = on,
            "banner_hovered" => self.privacy.banner_hovered = on,
            "banner_focused" => self.privacy.banner_focused = on,
            _ => return,
        }
        if let Some(ref mut b) = self.active_banner {
            b.paused = self.privacy.banner_paused();
            if self.privacy.is_redacted_surface() {
                b.msg = "通知内容已隐藏".to_string();
                b.redacted = true;
            }
        }
        let is_dnd = self.privacy.is_dnd_active(current_workspace);
        if was_dnd && !is_dnd {
            self.emit_dnd_exit_summary();
        }
        self.doc.revision = self.doc.revision.saturating_add(1);
    }

    fn emit_dnd_exit_summary(&mut self) {
        if !self.privacy.suppressed_during_dnd.is_empty() {
            let count = self.privacy.suppressed_during_dnd.len();
            let summary = format!("免打扰期间收到 {count} 条通知");
            self.privacy.last_dnd_summary = Some(summary.clone());
            self.panel_notice = Some(summary.clone());
            self.active_banner = Some(ActiveBanner {
                item_id: 0,
                title: "免打扰摘要".to_string(),
                msg: if self.privacy.is_redacted_surface() {
                    "通知内容已隐藏".to_string()
                } else {
                    summary
                },
                source_app: "system".to_string(),
                workspace_id: 0,
                remaining_ms: DEFAULT_BANNER_TTL_MS,
                paused: self.privacy.banner_paused(),
                redacted: self.privacy.is_redacted_surface(),
            });
            self.privacy.suppressed_during_dnd.clear();
        }
    }

    /// Top-right non-focus-stealing banner rectangle in logical viewport pixels `(x, y, w, h)`.
    pub fn banner_rect(viewport_w: f32) -> (f32, f32, f32, f32) {
        let w = 340.0_f32.min((viewport_w - 32.0).max(200.0));
        let h = 84.0;
        let x = (viewport_w - w - 16.0).max(8.0);
        let y = 16.0;
        (x, y, w, h)
    }

    pub fn banner_contains(&self, x: f32, y: f32, viewport_w: f32) -> bool {
        if self.active_banner.is_none() {
            return false;
        }
        let (bx, by, bw, bh) = Self::banner_rect(viewport_w);
        x >= bx && x <= bx + bw && y >= by && y <= by + bh
    }

    /// Authenticate and ingest a raw `DesktopBus` record from an ACE app window.
    ///
    /// Rejects non-registered senders, disallowed verbs, and spoofed `system`/`urgent`
    /// identities fail-closed.
    pub fn ingest_app_bus(
        &mut self,
        sender: &AppSenderIdentity,
        record: &str,
        current_workspace: usize,
        now_epoch_s: u64,
    ) -> Result<Option<u64>, String> {
        let trimmed = record.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        if sender.app_id.trim().is_empty() || sender.slot == 0 {
            self.record_security_audit(
                now_epoch_s,
                &sender.app_id,
                Some(sender.slot),
                "unregistered_sender",
                trimmed,
            );
            return Err("unregistered_sender".into());
        }
        if !is_allowed_app_bus_verb(trimmed) {
            let verb = trimmed.split('\t').next().unwrap_or("");
            self.record_security_audit(
                now_epoch_s,
                &sender.app_id,
                Some(sender.slot),
                "disallowed_app_verb",
                verb,
            );
            return Err(format!("disallowed_app_verb:{verb}"));
        }

        let mut parts = trimmed.split('\t');
        let verb = parts.next().unwrap_or("");
        if verb == "log" {
            // `log` is permitted on the bus for syslog, but does not enter Notification Center.
            return Ok(None);
        }

        // `notify\t<kind>\t<msg>[\t<optional_claimed_source>]`
        let kind_raw = parts.next().unwrap_or("info");
        let msg_raw = parts.next().unwrap_or("").trim();
        let claimed_extra = parts.next().unwrap_or("").trim();
        if msg_raw.is_empty() {
            return Ok(None);
        }

        // Reject attempts by untrusted apps to spoof `system` / `host` / `urgent`.
        let lower_claimed = claimed_extra.to_ascii_lowercase();
        if !sender.trusted_surface
            && (sender.app_id.eq_ignore_ascii_case("system")
                || sender.app_id.eq_ignore_ascii_case("host")
                || lower_claimed == "system"
                || lower_claimed == "host"
                || lower_claimed == "privileged")
        {
            self.record_security_audit(
                now_epoch_s,
                if claimed_extra.is_empty() {
                    &sender.app_id
                } else {
                    claimed_extra
                },
                Some(sender.slot),
                "spoofed_system_identity",
                "notify",
            );
            return Err("spoofed_system_identity".into());
        }

        let kind = NotificationKind::parse_app_kind(kind_raw).unwrap_or(NotificationKind::Info);
        if kind == NotificationKind::Urgent && !sender.trusted_surface {
            self.record_security_audit(
                now_epoch_s,
                &sender.app_id,
                Some(sender.slot),
                "unauthorized_urgent_escalation",
                "notify",
            );
            return Err("unauthorized_urgent_escalation".into());
        }

        if self.disabled_sources.contains(&sender.app_id) {
            return Ok(None);
        }

        let id = self.push_notification(
            NotificationGroup::Recent,
            kind,
            sender.app_id.clone(),
            msg_raw.to_string(),
            sender.app_id.clone(),
            Some(sender.slot),
            Some(sender.generation),
            sender.workspace_id,
            sender.app_id.clone(),
            None,
            None,
            Vec::new(),
            sender.trusted_surface,
            false,
            current_workspace,
            now_epoch_s,
            None,
            None,
        );
        Ok(id)
    }

    fn record_security_audit(
        &mut self,
        epoch_s: u64,
        claimed_source: &str,
        slot: Option<u64>,
        reason: &str,
        raw_verb: &str,
    ) {
        self.security_audit.push(SecurityAuditEntry {
            epoch_s,
            claimed_source: claimed_source.to_string(),
            slot,
            reason: reason.to_string(),
            raw_verb: raw_verb.to_string(),
        });
        if self.security_audit.len() > 256 {
            let drain = self.security_audit.len() - 256;
            self.security_audit.drain(0..drain);
        }
    }

    /// Core notification insertion obeying `notes_enabled`, redaction, dedupe/watermark,
    /// banner/DND policy, retention cap, and atomic persistence.
    #[allow(clippy::too_many_arguments)]
    pub fn push_notification(
        &mut self,
        group: NotificationGroup,
        kind: NotificationKind,
        title: String,
        msg: String,
        source_app: String,
        source_slot: Option<u64>,
        source_gen: Option<u64>,
        workspace_id: usize,
        session_id: String,
        doc_ref: Option<String>,
        dedupe_key: Option<String>,
        mut actions: Vec<NotificationAction>,
        trusted_surface: bool,
        explicit_no_store: bool,
        current_workspace: usize,
        now_epoch_s: u64,
        task_key: Option<AcsTaskKey>,
        reminder_key: Option<ReminderTriggerKey>,
    ) -> Option<u64> {
        if !self.doc.notes_enabled && group == NotificationGroup::Recent && !trusted_surface {
            return None;
        }
        // Watermark guard: never replay a previously cleared dedupe_key at <= watermark.
        if let Some(ref dk) = dedupe_key {
            if let Some(&wm) = self.doc.cleared_watermarks.get(dk) {
                if now_epoch_s <= wm {
                    return None;
                }
            }
        }
        // Tail deduplication for identical recent app message within same source/workspace.
        if group == NotificationGroup::Recent && task_key.is_none() && reminder_key.is_none() {
            if let Some(top) = self.doc.items.first() {
                if top.source_app == source_app
                    && top.workspace_id == workspace_id
                    && top.msg == msg
                    && top.kind == kind
                    && now_epoch_s.saturating_sub(top.created_epoch_s) <= 2
                {
                    return Some(top.id);
                }
            }
        }

        actions.truncate(MAX_ACTIONS_PER_ITEM);
        let (clean_msg, msg_redacted) = redact_sensitive_text(&msg);
        let (clean_title, title_redacted) = redact_sensitive_text(&title);
        let sensitive_redacted = msg_redacted || title_redacted;
        let no_store = explicit_no_store
            || sensitive_redacted
            || self.doc.no_store_sources.contains(&source_app);

        let id = self.doc.next_id;
        self.doc.next_id = self.doc.next_id.saturating_add(1);
        self.doc.revision = self.doc.revision.saturating_add(1);

        let item = NotificationItem {
            id,
            rev: self.doc.revision,
            group,
            kind,
            title: clean_title.clone(),
            msg: clean_msg.clone(),
            at: format_epoch_hm(now_epoch_s),
            created_epoch_s: now_epoch_s,
            source_app: source_app.clone(),
            source_slot,
            source_gen,
            workspace_id,
            session_id,
            doc_ref,
            read: false,
            no_store,
            sensitive_redacted,
            dedupe_key,
            actions,
            task_key,
            reminder_key,
        };
        // Insert MRU (front = newest).
        self.doc.items.insert(0, item);

        // Banner policy (never steals focus; max 1 expanded banner; cross-workspace silent).
        if self.privacy.allows_banner(
            workspace_id,
            current_workspace,
            &source_app,
            kind,
            trusted_surface,
        ) {
            let redacted = self.privacy.is_redacted_surface();
            self.active_banner = Some(ActiveBanner {
                item_id: id,
                title: if redacted {
                    "新通知".to_string()
                } else {
                    clean_title
                },
                msg: if redacted {
                    "通知内容已隐藏".to_string()
                } else {
                    clean_msg
                },
                source_app,
                workspace_id,
                remaining_ms: DEFAULT_BANNER_TTL_MS,
                paused: self.privacy.banner_paused(),
                redacted,
            });
        } else if self.privacy.is_dnd_active(current_workspace) {
            self.privacy.suppressed_during_dnd.push(id);
        }

        self.enforce_retention(now_epoch_s);
        let _ = self.persist();
        Some(id)
    }

    /// Advance banner TTL timer; pauses when hovered, focused, or screen reader active.
    /// Dismissing a banner NEVER deletes the history item!
    pub fn tick_banner(&mut self, delta_ms: u64) -> bool {
        let Some(ref mut banner) = self.active_banner else {
            return false;
        };
        banner.paused = self.privacy.banner_paused();
        if banner.paused {
            return false;
        }
        if delta_ms >= banner.remaining_ms {
            self.active_banner = None;
            return true;
        }
        banner.remaining_ms -= delta_ms;
        false
    }

    /// Enforce retention cap: `<= max_items` AND `<= max_age_secs` (whichever hits first)
    /// for clearable `Recent` history items. Records watermarks so pruned items never replay.
    pub fn enforce_retention(&mut self, now_epoch_s: u64) -> usize {
        let mut removed = 0usize;
        let max_age = self.doc.max_age_secs;
        let max_items = self.doc.max_items;
        let mut recent_seen = 0usize;
        let mut kept = Vec::with_capacity(self.doc.items.len());
        for item in self.doc.items.drain(..) {
            if !item.group.is_clearable() {
                kept.push(item);
                continue;
            }
            let too_old = now_epoch_s > 0
                && item.created_epoch_s > 0
                && now_epoch_s.saturating_sub(item.created_epoch_s) > max_age;
            if too_old || recent_seen >= max_items {
                if let Some(ref dk) = item.dedupe_key {
                    let wm = self
                        .doc
                        .cleared_watermarks
                        .entry(dk.clone())
                        .or_insert(item.created_epoch_s);
                    *wm = (*wm).max(now_epoch_s.max(item.created_epoch_s));
                }
                self.doc
                    .cleared_watermarks
                    .insert(format!("id:{}", item.id), now_epoch_s.max(item.created_epoch_s));
                removed += 1;
            } else {
                recent_seen += 1;
                kept.push(item);
            }
        }
        self.doc.items = kept;
        if removed > 0 {
            self.doc.revision = self.doc.revision.saturating_add(1);
        }
        removed
    }

    /// Explicit read (AC-02): opening panel does NOT call this! Only body click or explicit mark.
    pub fn mark_read(&mut self, id: u64) -> bool {
        let Some(item) = self.doc.items.iter_mut().find(|i| i.id == id) else {
            return false;
        };
        if !item.read {
            item.read = true;
            self.doc.revision = self.doc.revision.saturating_add(1);
            item.rev = self.doc.revision;
            let _ = self.persist();
            return true;
        }
        false
    }

    pub fn mark_all_read(&mut self) -> usize {
        let mut count = 0usize;
        for item in &mut self.doc.items {
            if !item.read {
                item.read = true;
                count += 1;
            }
        }
        if count > 0 {
            self.doc.revision = self.doc.revision.saturating_add(1);
            let _ = self.persist();
        }
        count
    }

    /// Dismiss a single clearable notification by ID (never cancels ongoing ACS tasks!).
    pub fn dismiss_item(&mut self, id: u64, now_epoch_s: u64) -> bool {
        let Some(pos) = self.doc.items.iter().position(|i| i.id == id) else {
            return false;
        };
        if !self.doc.items[pos].group.is_clearable() {
            return false;
        }
        let item = self.doc.items.remove(pos);
        if let Some(ref dk) = item.dedupe_key {
            self.doc
                .cleared_watermarks
                .insert(dk.clone(), now_epoch_s.max(item.created_epoch_s));
        }
        self.doc
            .cleared_watermarks
            .insert(format!("id:{}", item.id), now_epoch_s.max(item.created_epoch_s));
        self.doc.revision = self.doc.revision.saturating_add(1);
        self.undo_buffer = Some(UndoClearBuffer {
            token_id: self.next_undo_token,
            created_epoch_s: now_epoch_s,
            expires_epoch_s: now_epoch_s.saturating_add(DEFAULT_UNDO_WINDOW_SECS),
            removed_items: vec![item],
        });
        self.next_undo_token = self.next_undo_token.saturating_add(1);
        let _ = self.persist();
        true
    }

    /// Snapshot-scoped filtered clear (AC-02):
    /// - Only removes items that match `self.filter` AND are clearable (`Recent`).
    /// - Preserves `Ongoing` and `ActionRequired` items and items outside the filter.
    /// - Records a short-window undo token; clearing NEVER cancels ACS tasks!
    pub fn clear_filtered_snapshot(&mut self, now_epoch_s: u64) -> Vec<u64> {
        let mut removed_items = Vec::new();
        let mut kept = Vec::with_capacity(self.doc.items.len());
        for item in self.doc.items.drain(..) {
            if item.group.is_clearable() && self.filter.matches(&item, now_epoch_s) {
                if let Some(ref dk) = item.dedupe_key {
                    self.doc
                        .cleared_watermarks
                        .insert(dk.clone(), now_epoch_s.max(item.created_epoch_s));
                }
                self.doc
                    .cleared_watermarks
                    .insert(format!("id:{}", item.id), now_epoch_s.max(item.created_epoch_s));
                removed_items.push(item);
            } else {
                kept.push(item);
            }
        }
        self.doc.items = kept;
        let removed_ids: Vec<u64> = removed_items.iter().map(|i| i.id).collect();
        if !removed_items.is_empty() {
            self.doc.revision = self.doc.revision.saturating_add(1);
            self.undo_buffer = Some(UndoClearBuffer {
                token_id: self.next_undo_token,
                created_epoch_s: now_epoch_s,
                expires_epoch_s: now_epoch_s.saturating_add(DEFAULT_UNDO_WINDOW_SECS),
                removed_items,
            });
            self.next_undo_token = self.next_undo_token.saturating_add(1);
            let _ = self.persist();
        }
        removed_ids
    }

    /// Short-window undo (AC-02): merges cleared snapshot back by `(id, rev)` without
    /// deleting new arrivals and without reviving invalidated actions.
    pub fn undo_clear(&mut self, now_epoch_s: u64) -> usize {
        let Some(buf) = self.undo_buffer.take() else {
            return 0;
        };
        if now_epoch_s > buf.expires_epoch_s {
            return 0;
        }
        let existing_ids: BTreeMap<u64, u64> =
            self.doc.items.iter().map(|i| (i.id, i.rev)).collect();
        let mut restored = 0usize;
        for mut item in buf.removed_items {
            if let Some(&cur_rev) = existing_ids.get(&item.id) {
                if cur_rev >= item.rev {
                    continue;
                }
            }
            // F-01: Never revive invalidated actions (expired/revoked/superseded ACS grant,
            // terminal task, or deleted reminder object).
            for act in &mut item.actions {
                if let Some(ref tk) = item.task_key {
                    if let Some(rec) = self.acs_tasks.get(tk) {
                        let grant_ok = self
                            .acs_grants
                            .get(&(rec.principal.clone(), tk.provider_id.clone()))
                            .is_some_and(|g| {
                                now_epoch_s <= g.expires_epoch_s
                                    && g.service_instance_id == rec.service_instance_id
                                    && g.grant_rev == act.grant_rev
                                    && g.allowed_actions.contains(&act.id)
                            });
                        if rec.state.is_terminal() || !grant_ok {
                            act.valid = false;
                        }
                    } else {
                        act.valid = false;
                    }
                }
                if let Some(ref rk) = item.reminder_key {
                    if self
                        .doc
                        .deleted_reminder_objects
                        .get(&(rk.provider_id.clone(), rk.object_id.clone()))
                        .is_some_and(|&del_rev| del_rev >= rk.object_rev)
                    {
                        act.valid = false;
                    }
                }
            }
            self.doc
                .cleared_watermarks
                .remove(&format!("id:{}", item.id));
            if let Some(ref dk) = item.dedupe_key {
                self.doc.cleared_watermarks.remove(dk);
            }
            self.doc.items.push(item);
            restored += 1;
        }
        // Restore deterministic ordering: Ongoing -> ActionRequired -> Recent, then newest first.
        self.doc
            .items
            .sort_by(|a, b| a.group.cmp(&b.group).then_with(|| b.id.cmp(&a.id)));
        if restored > 0 {
            self.doc.revision = self.doc.revision.saturating_add(1);
            let _ = self.persist();
        }
        restored
    }

    /// Resolve body click (marks item read + resolves workspace/window/document target).
    pub fn open_item(
        &mut self,
        id: u64,
        live_windows: &[LiveWindowRef],
        registered_apps: &BTreeSet<String>,
    ) -> Option<JumpResolution> {
        self.mark_read(id);
        let item = self.doc.items.iter().find(|i| i.id == id)?.clone();
        if item.source_app.trim().is_empty() {
            let exp = "旧通知或系统记录无可用来源应用（可在启动器中查找相关应用）".to_string();
            self.last_jump_explanation = Some(exp.clone());
            self.panel_notice = Some(exp.clone());
            return Some(JumpResolution::MissingSource {
                item_id: id,
                app_id: String::new(),
                explanation: exp,
                lookup_hint: "可在应用启动器中搜索相关应用".to_string(),
            });
        }
        // Prefer exact `(slot, generation)` match if still live, else matching `app_id`.
        if let Some(win) = live_windows.iter().find(|w| {
            item.source_slot == Some(w.slot)
                && item.source_gen.is_none_or(|g| g == w.generation)
                && w.app_id == item.source_app
        }) {
            self.last_jump_explanation = None;
            return Some(JumpResolution::FocusWindow {
                item_id: id,
                app_id: win.app_id.clone(),
                workspace_id: win.workspace_id,
                slot: win.slot,
                doc_ref: item.doc_ref.or_else(|| win.doc_ref.clone()),
            });
        }
        if let Some(win) = live_windows.iter().find(|w| w.app_id == item.source_app) {
            self.last_jump_explanation = None;
            return Some(JumpResolution::FocusWindow {
                item_id: id,
                app_id: win.app_id.clone(),
                workspace_id: win.workspace_id,
                slot: win.slot,
                doc_ref: item.doc_ref.or_else(|| win.doc_ref.clone()),
            });
        }
        if registered_apps.contains(&item.source_app) {
            self.last_jump_explanation = None;
            return Some(JumpResolution::LaunchApp {
                item_id: id,
                app_id: item.source_app,
                workspace_id: item.workspace_id,
                doc_ref: item.doc_ref,
            });
        }
        let exp = format!(
            "来源应用 {} 当前不可用或已卸载（可在启动器中查找）",
            item.source_app
        );
        self.last_jump_explanation = Some(exp.clone());
        self.panel_notice = Some(exp.clone());
        Some(JumpResolution::MissingSource {
            item_id: id,
            app_id: item.source_app.clone(),
            explanation: exp,
            lookup_hint: format!("在启动器中查找 {}", item.source_app),
        })
    }

    /// Return filtered items sorted by group (`Ongoing`, `ActionRequired`, `Recent`)
    /// then newest first, with privacy redaction applied when `locked || screen_sharing`.
    pub fn visible_items(&self, now_epoch_s: u64) -> Vec<NotificationItem> {
        let mut out: Vec<NotificationItem> = self
            .doc
            .items
            .iter()
            .filter(|i| self.filter.matches(i, now_epoch_s))
            .cloned()
            .collect();
        out.sort_by(|a, b| a.group.cmp(&b.group).then_with(|| b.id.cmp(&a.id)));
        if self.privacy.is_redacted_surface() {
            for it in &mut out {
                it.msg = "通知内容已隐藏".to_string();
                it.doc_ref = None;
                it.sensitive_redacted = true;
            }
        }
        out
    }

    /// Group visible items into threads by `(source_app, session_id)` for expandable display.
    pub fn threaded_groups(&self, now_epoch_s: u64) -> BTreeMap<(String, String), Vec<u64>> {
        let mut threads: BTreeMap<(String, String), Vec<u64>> = BTreeMap::new();
        for item in self.visible_items(now_epoch_s) {
            threads
                .entry((item.source_app.clone(), item.session_id.clone()))
                .or_default()
                .push(item.id);
        }
        threads
    }

    /// Project current filtered items into compiled Shell `NotesSnapshot` wire format.
    pub fn build_notes_snapshot(
        &self,
        visible: bool,
        panel_max_h: u32,
        now_epoch_s: u64,
    ) -> NotesSnapshot {
        let items = self.visible_items(now_epoch_s);
        let mut note_ids = Vec::with_capacity(items.len());
        let mut note_kinds = Vec::with_capacity(items.len());
        let mut note_msgs = Vec::with_capacity(items.len());
        let mut note_ats = Vec::with_capacity(items.len());
        let mut note_apps = Vec::with_capacity(items.len());
        let mut note_act1_ids = Vec::with_capacity(items.len());
        let mut note_act1_labels = Vec::with_capacity(items.len());
        let mut note_act2_ids = Vec::with_capacity(items.len());
        let mut note_act2_labels = Vec::with_capacity(items.len());
        let mut wm_notes = Vec::with_capacity(items.len());

        let selected_id = if items.is_empty() {
            String::new()
        } else {
            items[self.selected_index.min(items.len() - 1)]
                .id
                .to_string()
        };
        let focused_action = match self.selected_action_slot {
            Some(0) => "1".to_string(),
            Some(1) => "2".to_string(),
            _ => String::new(),
        };

        for it in &items {
            let prefix = match it.group {
                NotificationGroup::Ongoing => "[进行中] ",
                NotificationGroup::ActionRequired => "[需处理] ",
                NotificationGroup::Recent => "",
            };
            let unread_mark = if !it.read { "● " } else { "" };
            let rendered_msg = format!("{unread_mark}{prefix}{}", it.msg);
            let kind_str = it.kind.as_wire().to_string();
            let valid_acts: Vec<&NotificationAction> =
                it.actions.iter().filter(|a| a.valid).take(2).collect();
            let (a1_id, a1_lbl) = valid_acts
                .first()
                .map(|a| (a.id.clone(), a.label.clone()))
                .unwrap_or_default();
            let (a2_id, a2_lbl) = valid_acts
                .get(1)
                .map(|a| (a.id.clone(), a.label.clone()))
                .unwrap_or_default();

            note_ids.push(it.id.to_string());
            note_kinds.push(kind_str.clone());
            note_msgs.push(rendered_msg.clone());
            note_ats.push(it.at.clone());
            note_apps.push(it.source_app.clone());
            note_act1_ids.push(a1_id);
            note_act1_labels.push(a1_lbl);
            note_act2_ids.push(a2_id);
            note_act2_labels.push(a2_lbl);
            wm_notes.push(ShellNote {
                id: it.id,
                kind: kind_str,
                msg: rendered_msg,
                at: it.at.clone(),
                app: it.source_app.clone(),
            });
        }

        let panel_notice = if self.privacy.is_redacted_surface() {
            String::new()
        } else {
            self.panel_notice
                .clone()
                .or_else(|| self.last_jump_explanation.clone())
                .or_else(|| self.privacy.last_dnd_summary.clone())
                .unwrap_or_default()
        };

        NotesSnapshot {
            hosted: true,
            visible,
            panel_max_h,
            note_ids,
            note_kinds,
            note_msgs,
            note_ats,
            note_apps,
            note_act1_ids,
            note_act1_labels,
            note_act2_ids,
            note_act2_labels,
            note_selected_id: selected_id,
            note_focused_action: focused_action,
            panel_notice,
            wm_notes,
            wm_notes_unread: self.unread_count(),
            events: vec![ShellEvent::RebuildNotes],
        }
    }

    pub fn shell_notes(&self, now_epoch_s: u64) -> Vec<ShellNote> {
        self.build_notes_snapshot(false, 400, now_epoch_s).wm_notes
    }

    // -----------------------------------------------------------------------
    // ACS Task Summary & Action Receipts (AC-03 / V-03)
    // -----------------------------------------------------------------------

    /// Register current active service instance ID for an ACS provider (`auto-get`, `auto-man`).
    pub fn set_acs_service_instance(&mut self, provider_id: &str, instance_id: &str) {
        self.acs_active_instances
            .insert(provider_id.to_string(), instance_id.to_string());
    }

    /// Install or update an explicit ACS action grant (default is read-only / no grant).
    pub fn set_acs_grant(&mut self, grant: AcsActionGrant) {
        self.acs_active_instances
            .insert(grant.provider_id.clone(), grant.service_instance_id.clone());
        self.acs_grants
            .insert((grant.principal.clone(), grant.provider_id.clone()), grant);
    }

    /// Ingest an ACS task summary update from AutoGet or AutoMan.
    ///
    /// Enforces:
    /// - Namespaced `(provider_id, task_id)` isolation
    /// - Stale `service_instance_id` fencing
    /// - Out-of-order `event_seq` monotonic guard
    /// - Terminal notification emitted at most ONCE per task
    pub fn ingest_acs_task_event(
        &mut self,
        ev: AcsTaskEvent,
        current_workspace: usize,
    ) -> Result<Option<u64>, String> {
        if ev.provider_id.trim().is_empty() || ev.task_id.trim().is_empty() {
            return Err("invalid_task_identity".into());
        }
        // Fence stale service instance reconnects.
        if let Some(active) = self.acs_active_instances.get(&ev.provider_id) {
            if active != &ev.service_instance_id {
                return Err(format!(
                    "stale_service_instance:expected={active},got={}",
                    ev.service_instance_id
                ));
            }
        } else {
            self.acs_active_instances
                .insert(ev.provider_id.clone(), ev.service_instance_id.clone());
        }

        let key = AcsTaskKey {
            provider_id: ev.provider_id.clone(),
            task_id: ev.task_id.clone(),
        };

        // Check out-of-order sequence & already-terminal guard.
        if let Some(existing) = self.acs_tasks.get(&key) {
            if existing.principal != ev.principal {
                return Err("principal_scope_mismatch".into());
            }
            if ev.event_seq <= existing.last_seq {
                return Ok(existing.notification_id);
            }
            if existing.state.is_terminal() && ev.state == existing.state {
                return Ok(existing.notification_id);
            }
        }

        let grant = self
            .acs_grants
            .get(&(ev.principal.clone(), ev.provider_id.clone()))
            .filter(|g| {
                g.service_instance_id == ev.service_instance_id && ev.epoch_s <= g.expires_epoch_s
            });

        let mut actions = Vec::new();
        if let Some(g) = grant {
            if ev.state == AcsTaskState::Running && g.allowed_actions.contains("pause") {
                actions.push(NotificationAction {
                    id: "pause".into(),
                    label: "暂停".into(),
                    valid: true,
                    grant_rev: g.grant_rev,
                });
            } else if ev.state == AcsTaskState::Paused && g.allowed_actions.contains("resume") {
                actions.push(NotificationAction {
                    id: "resume".into(),
                    label: "继续".into(),
                    valid: true,
                    grant_rev: g.grant_rev,
                });
            } else if ev.state == AcsTaskState::Failed && g.allowed_actions.contains("retry") {
                actions.push(NotificationAction {
                    id: "retry".into(),
                    label: "重试".into(),
                    valid: true,
                    grant_rev: g.grant_rev,
                });
            }
            if ev.state.is_ongoing() && g.allowed_actions.contains("cancel") {
                actions.push(NotificationAction {
                    id: "cancel".into(),
                    label: "取消".into(),
                    valid: true,
                    grant_rev: g.grant_rev,
                });
            }
        }
        actions.truncate(MAX_ACTIONS_PER_ITEM);

        let group = match ev.state {
            AcsTaskState::Queued | AcsTaskState::Running | AcsTaskState::Paused => {
                NotificationGroup::Ongoing
            }
            AcsTaskState::Failed => NotificationGroup::ActionRequired,
            AcsTaskState::Completed | AcsTaskState::Cancelled => NotificationGroup::Recent,
        };
        let kind = match ev.state {
            AcsTaskState::Completed => NotificationKind::Success,
            AcsTaskState::Failed => NotificationKind::Error,
            AcsTaskState::Cancelled => NotificationKind::Warning,
            _ => NotificationKind::Info,
        };
        let msg = format!(
            "[{}] {} ({}%){}",
            ev.provider_id,
            ev.title,
            ev.progress_pct.min(100),
            if ev.detail.is_empty() {
                String::new()
            } else {
                format!(" · {}", ev.detail)
            }
        );

        let already_terminal_notified = self.doc.acs_terminal_notified.contains(&key);
        let existing_nid = self.acs_tasks.get(&key).and_then(|r| r.notification_id);

        let nid = if ev.state.is_terminal() && already_terminal_notified {
            // Terminal notification already emitted once — update record without emitting a duplicate!
            existing_nid
        } else if let Some(eid) = existing_nid {
            if let Some(item) = self.doc.items.iter_mut().find(|i| i.id == eid) {
                item.group = group;
                item.kind = kind;
                item.msg = redact_sensitive_text(&msg).0;
                item.at = format_epoch_hm(ev.epoch_s);
                item.actions = actions;
                if ev.state.is_terminal() {
                    item.read = false;
                }
                self.doc.revision = self.doc.revision.saturating_add(1);
                item.rev = self.doc.revision;
                if ev.state.is_terminal() {
                    self.doc.acs_terminal_notified.insert(key.clone());
                }
                let _ = self.persist();
                Some(eid)
            } else {
                // Previous notification was dismissed; only emit a fresh one on terminal transition.
                if ev.state.is_terminal() || ev.state.is_ongoing() {
                    let new_id = self.push_notification(
                        group,
                        kind,
                        ev.title.clone(),
                        msg,
                        ev.provider_id.clone(),
                        None,
                        None,
                        ev.workspace_id,
                        format!("{}:{}", ev.provider_id, ev.task_id),
                        ev.doc_ref.clone(),
                        Some(format!("acs:{}:{}", ev.provider_id, ev.task_id)),
                        actions,
                        false,
                        false,
                        current_workspace,
                        ev.epoch_s,
                        Some(key.clone()),
                        None,
                    );
                    if ev.state.is_terminal() {
                        self.doc.acs_terminal_notified.insert(key.clone());
                        let _ = self.persist();
                    }
                    new_id
                } else {
                    None
                }
            }
        } else {
            let new_id = self.push_notification(
                group,
                kind,
                ev.title.clone(),
                msg,
                ev.provider_id.clone(),
                None,
                None,
                ev.workspace_id,
                format!("{}:{}", ev.provider_id, ev.task_id),
                ev.doc_ref.clone(),
                Some(format!("acs:{}:{}", ev.provider_id, ev.task_id)),
                actions,
                false,
                false,
                current_workspace,
                ev.epoch_s,
                Some(key.clone()),
                None,
            );
            if ev.state.is_terminal() {
                self.doc.acs_terminal_notified.insert(key.clone());
                let _ = self.persist();
            }
            new_id
        };

        self.acs_tasks.insert(
            key.clone(),
            AcsTaskRecord {
                key,
                principal: ev.principal,
                service_instance_id: ev.service_instance_id,
                title: ev.title,
                state: ev.state,
                progress_pct: ev.progress_pct.min(100),
                last_seq: ev.event_seq,
                terminal_notified: ev.state.is_terminal() || already_terminal_notified,
                notification_id: nid,
                workspace_id: ev.workspace_id,
                doc_ref: ev.doc_ref,
                detail: ev.detail,
                pending_requery: None,
            },
        );
        Ok(nid)
    }

    /// Dispatch a user-initiated ACS task action (`pause`/`resume`/`retry`/`cancel`).
    ///
    /// Enforces:
    /// - Read-only by default (no grant -> `Denied("permission_denied")`)
    /// - Principal, active `service_instance_id`, `grant_rev`, expiry checks
    /// - Explicit confirmation check for destructive actions like `cancel`
    /// - Timeout / lost-receipt requery (never blind resend!)
    #[allow(clippy::too_many_arguments)]
    pub fn request_acs_action(
        &mut self,
        principal: &str,
        provider_id: &str,
        task_id: &str,
        action: &str,
        request_id: &str,
        confirmed: bool,
        receipt_lost: bool,
        now_epoch_s: u64,
    ) -> AcsActionResult {
        if self.disabled_actions.contains(action) {
            return AcsActionResult::Denied {
                provider_id: provider_id.into(),
                task_id: task_id.into(),
                action: action.into(),
                code: "action_disabled_fallback".into(),
            };
        }
        let key = AcsTaskKey {
            provider_id: provider_id.into(),
            task_id: task_id.into(),
        };
        let Some(rec) = self.acs_tasks.get(&key).cloned() else {
            return AcsActionResult::Denied {
                provider_id: provider_id.into(),
                task_id: task_id.into(),
                action: action.into(),
                code: "task_not_found".into(),
            };
        };
        if rec.principal != principal {
            return AcsActionResult::Denied {
                provider_id: provider_id.into(),
                task_id: task_id.into(),
                action: action.into(),
                code: "principal_scope_mismatch".into(),
            };
        }
        let Some(grant) = self
            .acs_grants
            .get(&(principal.to_string(), provider_id.to_string()))
            .cloned()
        else {
            return AcsActionResult::Denied {
                provider_id: provider_id.into(),
                task_id: task_id.into(),
                action: action.into(),
                code: "permission_denied".into(),
            };
        };
        if now_epoch_s > grant.expires_epoch_s {
            return AcsActionResult::Denied {
                provider_id: provider_id.into(),
                task_id: task_id.into(),
                action: action.into(),
                code: "grant_expired".into(),
            };
        }
        if self
            .acs_active_instances
            .get(provider_id)
            .is_some_and(|active| active != &grant.service_instance_id || active != &rec.service_instance_id)
        {
            return AcsActionResult::Denied {
                provider_id: provider_id.into(),
                task_id: task_id.into(),
                action: action.into(),
                code: "stale_service_instance".into(),
            };
        }
        if !grant.allowed_actions.contains(action) {
            return AcsActionResult::Denied {
                provider_id: provider_id.into(),
                task_id: task_id.into(),
                action: action.into(),
                code: "permission_denied".into(),
            };
        }
        if (action == "cancel" || grant.requires_confirmation) && !confirmed {
            return AcsActionResult::ConfirmationRequired {
                provider_id: provider_id.into(),
                task_id: task_id.into(),
                action: action.into(),
            };
        }
        // Idempotent lost-receipt guard: if `request_id` is already inflight or receipt was lost,
        // requery provider state instead of blind-resending the mutation!
        if self.acs_inflight_requests.contains_key(request_id) || receipt_lost {
            self.acs_inflight_requests
                .entry(request_id.to_string())
                .or_insert_with(|| (key.clone(), action.to_string()));
            self.acs_requery_invocations += 1;
            if let Some(mut_rec) = self.acs_tasks.get_mut(&key) {
                mut_rec.pending_requery = Some(request_id.to_string());
            }
            return AcsActionResult::PendingRequery {
                request_id: request_id.into(),
                provider_id: provider_id.into(),
                task_id: task_id.into(),
                reason: "timeout_or_lost_receipt_requery".into(),
            };
        }

        self.acs_inflight_requests
            .insert(request_id.to_string(), (key, action.to_string()));
        if action == "cancel" {
            self.acs_cancel_invocations += 1;
        }
        AcsActionResult::Accepted {
            request_id: request_id.into(),
            provider_id: provider_id.into(),
            task_id: task_id.into(),
            action: action.into(),
        }
    }

    // -----------------------------------------------------------------------
    // External Reminders Consumption (AC-04 / V-04)
    // -----------------------------------------------------------------------

    /// Mark an external reminder provider (`012-clock`, `016-calendar`, `013-todo`)
    /// as delivered or still pending. Shell NEVER fabricates local timers!
    pub fn set_reminder_provider_status(
        &mut self,
        provider_id: &str,
        status: ReminderProviderStatus,
    ) {
        self.reminder_providers
            .insert(provider_id.to_string(), status);
    }

    /// Record that an external provider object was deleted at `object_rev`.
    pub fn mark_reminder_object_deleted(&mut self, provider_id: &str, object_id: &str, rev: u64) {
        let key = (provider_id.to_string(), object_id.to_string());
        let entry = self.doc.deleted_reminder_objects.entry(key).or_insert(rev);
        *entry = (*entry).max(rev);
        // Invalidate snooze/reschedule actions on existing notifications for this object.
        for item in &mut self.doc.items {
            if let Some(ref rk) = item.reminder_key {
                if rk.provider_id == provider_id && rk.object_id == object_id {
                    for act in &mut item.actions {
                        act.valid = false;
                    }
                }
            }
        }
        self.doc.revision = self.doc.revision.saturating_add(1);
        let _ = self.persist();
    }

    /// Consume a trigger receipt emitted by an external scheduling provider.
    ///
    /// - Rejects providers whose scheduler delivery is still `PendingProvider`.
    /// - Drops deleted/expired objects (0 false triggers).
    /// - Deduplicates by `(provider_id, object_id, trigger_epoch_s, object_rev)` across
    ///   timezone shifts, sleep wakeups, and restarts so each valid trigger arrives ONCE.
    pub fn consume_reminder_trigger(
        &mut self,
        receipt: ReminderTriggerReceipt,
        current_workspace: usize,
    ) -> Result<Option<u64>, String> {
        let status = self
            .reminder_providers
            .get(&receipt.provider_id)
            .copied()
            .unwrap_or(ReminderProviderStatus::PendingProvider);
        if status == ReminderProviderStatus::PendingProvider {
            return Err(format!("provider_pending:{}", receipt.provider_id));
        }

        if receipt.object_deleted {
            self.mark_reminder_object_deleted(
                &receipt.provider_id,
                &receipt.object_id,
                receipt.object_rev,
            );
            return Ok(None);
        }
        if receipt.expired {
            return Ok(None);
        }
        if self
            .doc
            .deleted_reminder_objects
            .get(&(receipt.provider_id.clone(), receipt.object_id.clone()))
            .is_some_and(|&del_rev| del_rev >= receipt.object_rev)
        {
            return Ok(None);
        }

        let key = ReminderTriggerKey {
            provider_id: receipt.provider_id.clone(),
            object_id: receipt.object_id.clone(),
            trigger_epoch_s: receipt.trigger_epoch_s,
            object_rev: receipt.object_rev,
        };
        if !self.doc.delivered_reminders.insert(key.clone()) {
            // Already delivered (e.g. duplicate wakeup/timezone/restart replay).
            return Ok(None);
        }

        let actions = vec![
            NotificationAction {
                id: "snooze_10m".into(),
                label: "稍后10分钟".into(),
                valid: true,
                grant_rev: receipt.object_rev,
            },
            NotificationAction {
                id: "dismiss_reminder".into(),
                label: "完成".into(),
                valid: true,
                grant_rev: receipt.object_rev,
            },
        ];
        let id = self.push_notification(
            NotificationGroup::ActionRequired,
            NotificationKind::Info,
            receipt.title,
            receipt.body,
            receipt.provider_id.clone(),
            None,
            None,
            receipt.workspace_id,
            format!("reminder:{}:{}", receipt.provider_id, receipt.object_id),
            receipt.doc_ref,
            Some(format!(
                "rem:{}:{}:{}:{}",
                receipt.provider_id, receipt.object_id, receipt.trigger_epoch_s, receipt.object_rev
            )),
            actions,
            false,
            false,
            current_workspace,
            receipt.received_epoch_s,
            None,
            Some(key),
        );
        Ok(id)
    }

    /// Forward a snooze / reschedule / delete intent back to the owning provider
    /// (Shell never executes local scheduling timers).
    pub fn forward_reminder_intent(
        &mut self,
        notification_id: u64,
        intent: &str,
        new_trigger_epoch_s: Option<u64>,
    ) -> Result<ReminderProviderIntent, String> {
        let item = self
            .doc
            .items
            .iter_mut()
            .find(|i| i.id == notification_id)
            .ok_or_else(|| "notification_not_found".to_string())?;
        let rk = item
            .reminder_key
            .clone()
            .ok_or_else(|| "not_a_reminder".to_string())?;
        if self
            .doc
            .deleted_reminder_objects
            .get(&(rk.provider_id.clone(), rk.object_id.clone()))
            .is_some_and(|&del_rev| del_rev >= rk.object_rev)
        {
            return Err("reminder_object_deleted".into());
        }
        let fwd = ReminderProviderIntent {
            provider_id: rk.provider_id,
            object_id: rk.object_id,
            object_rev: rk.object_rev,
            intent: intent.to_string(),
            new_trigger_epoch_s,
        };
        // Move handled reminder from ActionRequired to Recent & read so user can clear it.
        item.group = NotificationGroup::Recent;
        item.read = true;
        self.doc.revision = self.doc.revision.saturating_add(1);
        item.rev = self.doc.revision;
        self.forwarded_reminder_intents.push(fwd.clone());
        let _ = self.persist();
        Ok(fwd)
    }

    /// Move keyboard focus index within currently visible rows (`delta = -1 | +1`).
    pub fn move_selection(&mut self, delta: i32, now_epoch_s: u64) -> Option<u64> {
        let vis = self.visible_items(now_epoch_s);
        self.selected_action_slot = None;
        if vis.is_empty() {
            self.selected_index = 0;
            return None;
        }
        let len = vis.len() as i32;
        let next = (self.selected_index as i32 + delta).rem_euclid(len) as usize;
        self.selected_index = next;
        Some(vis[next].id)
    }

    /// Cycle keyboard `Tab` focus across valid action buttons on the selected notification.
    pub fn cycle_selected_action(&mut self, now_epoch_s: u64) -> Option<(u64, String)> {
        let vis = self.visible_items(now_epoch_s);
        if vis.is_empty() {
            self.selected_action_slot = None;
            return None;
        }
        let item = &vis[self.selected_index.min(vis.len() - 1)];
        let valid: Vec<&NotificationAction> =
            item.actions.iter().filter(|a| a.valid).take(2).collect();
        if valid.is_empty() {
            self.selected_action_slot = None;
            return None;
        }
        let next_slot = match self.selected_action_slot {
            None => Some(0),
            Some(i) if i + 1 < valid.len() => Some(i + 1),
            Some(_) => None,
        };
        self.selected_action_slot = next_slot;
        next_slot.map(|s| (item.id, valid[s].id.clone()))
    }

    /// Return `(item_id, action_id)` if a notification action button currently has Tab focus.
    pub fn focused_action(&self, now_epoch_s: u64) -> Option<(u64, String)> {
        let slot = self.selected_action_slot?;
        let vis = self.visible_items(now_epoch_s);
        if vis.is_empty() {
            return None;
        }
        let item = &vis[self.selected_index.min(vis.len() - 1)];
        let valid: Vec<&NotificationAction> =
            item.actions.iter().filter(|a| a.valid).take(2).collect();
        valid.get(slot).map(|a| (item.id, a.id.clone()))
    }

    pub fn selected_item_id(&self, now_epoch_s: u64) -> Option<u64> {
        let vis = self.visible_items(now_epoch_s);
        if vis.is_empty() {
            None
        } else {
            Some(vis[self.selected_index.min(vis.len() - 1)].id)
        }
    }

    /// Reconcile ongoing ACS tasks with PLAN-119's `ActivityIslandState` using the
    /// exact same `(provider_id, task_id)` `TaskActivityIdentity` (PLAN-121 §5.4 / AC-03).
    pub fn sync_tasks_to_island(
        &self,
        island: &mut crate::ui::desktop_widgets::ActivityIslandState,
    ) {
        use crate::ui::desktop_widgets::{
            ActivityItem, ActivityKind, IslandAction, TaskActivityIdentity,
        };
        for rec in self.acs_tasks.values() {
            let item_id = format!("acs:{}:{}", rec.key.provider_id, rec.key.task_id);
            if rec.state.is_ongoing() {
                let actions = self
                    .acs_grants
                    .get(&(rec.principal.clone(), rec.key.provider_id.clone()))
                    .map(|g| {
                        g.allowed_actions
                            .iter()
                            .take(2)
                            .map(|a| IslandAction {
                                id: a.clone(),
                                label: a.clone(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                island.upsert(ActivityItem {
                    id: item_id,
                    task_identity: TaskActivityIdentity {
                        provider_id: rec.key.provider_id.clone(),
                        task_id: rec.key.task_id.clone(),
                    },
                    kind: ActivityKind::Transfer,
                    title: rec.title.clone(),
                    subtitle: format!("{} · {}%", rec.key.provider_id, rec.progress_pct),
                    progress_pct: Some(rec.progress_pct),
                    pinned: false,
                    paused: rec.state == AcsTaskState::Paused,
                    private_title: false,
                    authorized_on_lockscreen: false,
                    actions,
                    updated_rev: rec.last_seq,
                });
            } else {
                island.remove(&item_id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn music_sender(ws: usize) -> AppSenderIdentity {
        AppSenderIdentity {
            app_id: "020-music-player".into(),
            slot: 1,
            generation: 1,
            workspace_id: ws,
            trusted_surface: false,
        }
    }

    #[test]
    fn ac01_authenticated_music_notify_and_spoof_rejection() {
        let mut host = NotificationCenterHost::new_in_memory();
        let sender = music_sender(1);
        let id = host
            .ingest_app_bus(
                &sender,
                "notify\tinfo\t本地曲库为空：E:\\Music\\（FLAC / MP3 / WAV）",
                1,
                1_700_000_000,
            )
            .unwrap()
            .expect("music notify accepted");
        assert_eq!(host.unread_count(), 1);
        assert_eq!(host.badge_text(), "1");

        // Spoofed system identity & urgent escalation & privileged verb MUST be rejected.
        assert!(host
            .ingest_app_bus(&sender, "notify\turgent\tfake alert", 1, 1_700_000_001)
            .is_err());
        assert!(host
            .ingest_app_bus(&sender, "notify\tinfo\tfake\tsystem", 1, 1_700_000_002)
            .is_err());
        assert!(host
            .ingest_app_bus(&sender, "shutdown", 1, 1_700_000_003)
            .is_err());
        assert_eq!(host.security_audit.len(), 3);
        assert_eq!(host.doc.items.len(), 1);

        // Dismiss clears the real item.
        assert!(host.dismiss_item(id, 1_700_000_004));
        assert!(host.doc.items.is_empty());
        assert_eq!(host.unread_count(), 0);
        assert_eq!(host.badge_text(), "");
    }

    #[test]
    fn ac02_explicit_read_filtered_clear_new_arrival_and_undo_merge() {
        let mut host = NotificationCenterHost::new_in_memory();
        let now = 1_700_000_100;
        // 12 unread items across 2 workspaces + 1 ongoing + 1 action_required + 1 legacy no-source.
        for i in 0..10 {
            host.push_notification(
                NotificationGroup::Recent,
                NotificationKind::Info,
                "Music".into(),
                format!("msg {i}"),
                "020-music-player".into(),
                Some(1),
                Some(1),
                if i % 2 == 0 { 1 } else { 2 },
                "s1".into(),
                Some(format!("doc-{i}")),
                None,
                vec![],
                false,
                false,
                1,
                now + i,
                None,
                None,
            );
        }
        // Legacy no-source item
        let legacy_id = host
            .push_notification(
                NotificationGroup::Recent,
                NotificationKind::Info,
                "Legacy".into(),
                "legacy note".into(),
                String::new(),
                None,
                None,
                1,
                String::new(),
                None,
                None,
                vec![],
                true,
                false,
                1,
                now + 20,
                None,
                None,
            )
            .unwrap();
        // Ongoing & ActionRequired MUST survive filtered clear
        let ongoing_id = host
            .push_notification(
                NotificationGroup::Ongoing,
                NotificationKind::Info,
                "DL".into(),
                "downloading".into(),
                "auto-get".into(),
                None,
                None,
                1,
                "dl:1".into(),
                None,
                None,
                vec![],
                false,
                false,
                1,
                now + 21,
                None,
                None,
            )
            .unwrap();
        let req_id = host
            .push_notification(
                NotificationGroup::ActionRequired,
                NotificationKind::Error,
                "Err".into(),
                "need retry".into(),
                "auto-man".into(),
                None,
                None,
                2,
                "am:1".into(),
                None,
                None,
                vec![],
                false,
                false,
                1,
                now + 22,
                None,
                None,
            )
            .unwrap();

        // Badge is "9+" when unread > 9, and building snapshot (opening panel) does NOT clear unread!
        assert_eq!(host.badge_text(), "9+");
        let _snap = host.build_notes_snapshot(true, 400, now + 25);
        assert_eq!(host.unread_count(), 13);

        // Filter unread + workspace 1 and clear -> deletes only Recent items in ws 1!
        host.filter.unread_only = true;
        host.filter.workspace_id = Some(1);
        let cleared = host.clear_filtered_snapshot(now + 30);
        assert_eq!(cleared.len(), 6); // 5 music ws1 + 1 legacy ws1
        assert!(host.doc.items.iter().any(|i| i.id == ongoing_id));
        assert!(host.doc.items.iter().any(|i| i.id == req_id));

        // New arrival during undo window MUST stay intact after undo!
        let new_id = host
            .push_notification(
                NotificationGroup::Recent,
                NotificationKind::Success,
                "New".into(),
                "arrived after clear".into(),
                "015-notes".into(),
                Some(2),
                Some(1),
                1,
                "n1".into(),
                Some("note:1#L42".into()),
                None,
                vec![],
                false,
                false,
                1,
                now + 32,
                None,
                None,
            )
            .unwrap();

        let restored = host.undo_clear(now + 34);
        assert_eq!(restored, 6);
        assert!(host.doc.items.iter().any(|i| i.id == new_id));
        assert!(host.doc.items.iter().any(|i| i.id == legacy_id));

        // Opening legacy no-source item marks read and gives explicit explanation.
        let jump = host.open_item(legacy_id, &[], &BTreeSet::new()).unwrap();
        assert!(matches!(jump, JumpResolution::MissingSource { .. }));
        assert!(host.doc.items.iter().find(|i| i.id == legacy_id).unwrap().read);
    }

    #[test]
    fn ac03_acs_task_namespace_isolation_and_read_only_guard() {
        let mut host = NotificationCenterHost::new_in_memory();
        let now = 1_700_001_000;
        // Same local task_id "t-001" in BOTH auto-get and auto-man!
        host.ingest_acs_task_event(
            AcsTaskEvent {
                provider_id: "auto-get".into(),
                task_id: "t-001".into(),
                principal: "auto-get-center".into(),
                service_instance_id: "inst-get-1".into(),
                title: "Ubuntu ISO".into(),
                state: AcsTaskState::Running,
                progress_pct: 40,
                event_seq: 2,
                workspace_id: 1,
                doc_ref: Some("Downloads/ubuntu.iso".into()),
                detail: String::new(),
                epoch_s: now,
            },
            1,
        )
        .unwrap();
        host.ingest_acs_task_event(
            AcsTaskEvent {
                provider_id: "auto-man".into(),
                task_id: "t-001".into(),
                principal: "auto-man-ui".into(),
                service_instance_id: "inst-man-1".into(),
                title: "Install Brick".into(),
                state: AcsTaskState::Running,
                progress_pct: 60,
                event_seq: 2,
                workspace_id: 2,
                doc_ref: None,
                detail: String::new(),
                epoch_s: now,
            },
            1,
        )
        .unwrap();
        assert_eq!(host.acs_tasks.len(), 2);

        // Out-of-order seq=1 must be ignored (progress remains 40%).
        host.ingest_acs_task_event(
            AcsTaskEvent {
                provider_id: "auto-get".into(),
                task_id: "t-001".into(),
                principal: "auto-get-center".into(),
                service_instance_id: "inst-get-1".into(),
                title: "Ubuntu ISO".into(),
                state: AcsTaskState::Running,
                progress_pct: 10,
                event_seq: 1,
                workspace_id: 1,
                doc_ref: None,
                detail: String::new(),
                epoch_s: now + 1,
            },
            1,
        )
        .unwrap();
        assert_eq!(
            host.acs_tasks
                .get(&AcsTaskKey {
                    provider_id: "auto-get".into(),
                    task_id: "t-001".into(),
                })
                .unwrap()
                .progress_pct,
            40
        );

        // Without grant, cancel is denied (read-only default).
        let denied = host.request_acs_action(
            "auto-get-center",
            "auto-get",
            "t-001",
            "cancel",
            "req-1",
            true,
            false,
            now + 2,
        );
        assert!(matches!(denied, AcsActionResult::Denied { .. }));
        assert_eq!(host.acs_cancel_invocations, 0);

        // Grant pause + cancel; lost receipt triggers requery, NOT blind resend!
        host.set_acs_grant(AcsActionGrant {
            principal: "auto-get-center".into(),
            provider_id: "auto-get".into(),
            service_instance_id: "inst-get-1".into(),
            allowed_actions: ["pause".into(), "cancel".into()].into_iter().collect(),
            grant_rev: 1,
            expires_epoch_s: now + 3600,
            requires_confirmation: false,
        });
        let req = host.request_acs_action(
            "auto-get-center",
            "auto-get",
            "t-001",
            "pause",
            "req-pause-1",
            true,
            true,
            now + 3,
        );
        assert!(matches!(req, AcsActionResult::PendingRequery { .. }));
        assert_eq!(host.acs_requery_invocations, 1);

        // Terminal notification emitted ONCE even if repeated terminal events arrive.
        host.ingest_acs_task_event(
            AcsTaskEvent {
                provider_id: "auto-get".into(),
                task_id: "t-001".into(),
                principal: "auto-get-center".into(),
                service_instance_id: "inst-get-1".into(),
                title: "Ubuntu ISO".into(),
                state: AcsTaskState::Completed,
                progress_pct: 100,
                event_seq: 5,
                workspace_id: 1,
                doc_ref: None,
                detail: "done".into(),
                epoch_s: now + 10,
            },
            1,
        )
        .unwrap();
        let count_after_first = host.doc.items.len();
        host.clear_filtered_snapshot(now + 11);
        assert_eq!(host.acs_cancel_invocations, 0);
        host.ingest_acs_task_event(
            AcsTaskEvent {
                provider_id: "auto-get".into(),
                task_id: "t-001".into(),
                principal: "auto-get-center".into(),
                service_instance_id: "inst-get-1".into(),
                title: "Ubuntu ISO".into(),
                state: AcsTaskState::Completed,
                progress_pct: 100,
                event_seq: 6,
                workspace_id: 1,
                doc_ref: None,
                detail: "done replay".into(),
                epoch_s: now + 12,
            },
            1,
        )
        .unwrap();
        assert!(host.doc.items.len() < count_after_first);
    }

    #[test]
    fn ac04_reminders_dedupe_delete_and_pending_provider_honesty() {
        let mut host = NotificationCenterHost::new_in_memory();
        let now = 1_700_002_000;
        let receipt = ReminderTriggerReceipt {
            provider_id: "012-clock".into(),
            object_id: "alarm-1".into(),
            object_rev: 1,
            trigger_epoch_s: now,
            title: "Morning Alarm".into(),
            body: "07:00".into(),
            workspace_id: 1,
            doc_ref: Some("clock:alarm-1".into()),
            timezone_offset_min: 480,
            wakeup_catchup: true,
            object_deleted: false,
            expired: false,
            received_epoch_s: now + 30,
        };
        // Pending provider MUST fail honestly, never fabricate!
        assert!(host.consume_reminder_trigger(receipt.clone(), 1).is_err());

        host.set_reminder_provider_status("012-clock", ReminderProviderStatus::Delivered);
        let id = host
            .consume_reminder_trigger(receipt.clone(), 1)
            .unwrap()
            .expect("first trigger arrives");
        // Duplicate wakeup/timezone delivery deduplicates to None.
        assert!(host.consume_reminder_trigger(receipt, 1).unwrap().is_none());

        // Forward snooze to provider & delete object -> subsequent triggers produce 0 alerts.
        let fwd = host
            .forward_reminder_intent(id, "snooze", Some(now + 600))
            .unwrap();
        assert_eq!(fwd.provider_id, "012-clock");
        host.mark_reminder_object_deleted("012-clock", "alarm-1", 2);
        let deleted_res = host
            .consume_reminder_trigger(
                ReminderTriggerReceipt {
                    provider_id: "012-clock".into(),
                    object_id: "alarm-1".into(),
                    object_rev: 2,
                    trigger_epoch_s: now + 600,
                    title: "Morning Alarm".into(),
                    body: "07:10".into(),
                    workspace_id: 1,
                    doc_ref: None,
                    timezone_offset_min: 480,
                    wakeup_catchup: false,
                    object_deleted: false,
                    expired: false,
                    received_epoch_s: now + 600,
                },
                1,
            )
            .unwrap();
        assert!(deleted_res.is_none());
    }

    #[test]
    fn ac05_redaction_no_store_retention_and_restart_watermark() {
        let dir = std::env::temp_dir().join(format!(
            "plan121_ut_{}_{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let path = dir.join("notifications.json");
        let mut host = NotificationCenterHost::load_or_init(path.clone());
        host.set_retention_limits(3, 3600);
        host.set_no_store_source("vault-app", true);

        let now = 1_700_003_000;
        // OTP redaction + no_store never hits disk!
        let _otp_id = host.push_notification(
            NotificationGroup::Recent,
            NotificationKind::Info,
            "Auth".into(),
            "您的登录验证码是 482910，5分钟有效".into(),
            "vault-app".into(),
            None,
            None,
            1,
            "s".into(),
            None,
            None,
            vec![],
            false,
            false,
            1,
            now,
            None,
            None,
        );
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("482910"));
        let persisted_doc: NotificationStateDoc = serde_json::from_str(&raw).unwrap();
        assert!(persisted_doc.items.iter().all(|i| i.source_app != "vault-app"));

        // Push 5 normal items -> retention cap of 3 prunes oldest 2 and keeps watermarks.
        for i in 0..5 {
            host.push_notification(
                NotificationGroup::Recent,
                NotificationKind::Info,
                "App".into(),
                format!("normal {i}"),
                "015-notes".into(),
                None,
                None,
                1,
                "s".into(),
                None,
                Some(format!("dk-{i}")),
                vec![],
                false,
                false,
                1,
                now + i,
                None,
                None,
            );
        }
        assert_eq!(host.doc.items.len(), 3);

        // Lockscreen redacts projected snapshot.
        host.set_privacy_flag("locked", true, 1);
        let locked_snap = host.build_notes_snapshot(true, 400, now + 10);
        assert!(locked_snap
            .note_msgs
            .iter()
            .all(|m| m.contains("通知内容已隐藏")));

        // Cold restart preserves watermarks and never replays cleared/pruned dedupe keys!
        let mut reloaded = NotificationCenterHost::load_or_init(path.clone());
        assert_eq!(reloaded.doc.items.len(), 3);
        let replay = reloaded.push_notification(
            NotificationGroup::Recent,
            NotificationKind::Info,
            "App".into(),
            "normal 0".into(),
            "015-notes".into(),
            None,
            None,
            1,
            "s".into(),
            None,
            Some("dk-0".into()),
            vec![],
            false,
            false,
            1,
            now,
            None,
            None,
        );
        assert!(replay.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn f01_undo_never_revives_expired_or_revoked_grant_actions() {
        let mut host = NotificationCenterHost::new_in_memory();
        let now = 1_700_005_000;
        host.set_acs_grant(AcsActionGrant {
            principal: "auto-get-center".into(),
            provider_id: "auto-get".into(),
            service_instance_id: "inst-1".into(),
            allowed_actions: ["retry".into()].into_iter().collect(),
            grant_rev: 1,
            expires_epoch_s: now + 5,
            requires_confirmation: false,
        });
        let nid = host
            .ingest_acs_task_event(
                AcsTaskEvent {
                    provider_id: "auto-get".into(),
                    task_id: "t-exp".into(),
                    principal: "auto-get-center".into(),
                    service_instance_id: "inst-1".into(),
                    title: "ISO".into(),
                    state: AcsTaskState::Failed,
                    progress_pct: 50,
                    event_seq: 1,
                    workspace_id: 1,
                    doc_ref: None,
                    detail: "net err".into(),
                    epoch_s: now,
                },
                1,
            )
            .unwrap()
            .unwrap();
        // Move to Recent so dismiss_item puts it into undo buffer, then let grant expire!
        host.doc.items.iter_mut().find(|i| i.id == nid).unwrap().group = NotificationGroup::Recent;
        assert!(host.dismiss_item(nid, now + 1));
        // Undo at now + 6 (within 8s undo window, AFTER grant expired at now + 5).
        assert_eq!(host.undo_clear(now + 6), 1);
        let restored = host.doc.items.iter().find(|i| i.id == nid).unwrap();
        assert!(restored.actions.iter().all(|a| !a.valid));
    }

    #[test]
    fn f02_workspace_dnd_silences_exceptions_while_priority_allows_them() {
        let mut host = NotificationCenterHost::new_in_memory();
        host.privacy.dnd_exceptions.insert("017-chat".into());

        // Full DND blocks even exception sources (only trusted Urgent breaks through).
        host.set_workspace_dnd(1, WorkspaceDndPref::Dnd);
        assert!(!host.privacy.allows_banner(1, 1, "017-chat", NotificationKind::Info, false));
        assert!(host.privacy.allows_banner(1, 1, "system", NotificationKind::Urgent, true));

        // Priority mode admits explicit exception sources while blocking others.
        host.set_workspace_dnd(1, WorkspaceDndPref::Priority);
        assert!(host.privacy.allows_banner(1, 1, "017-chat", NotificationKind::Info, false));
        assert!(!host.privacy.allows_banner(1, 1, "020-music-player", NotificationKind::Info, false));
    }
}
