//! PLAN-119 (UX-03): Live Interactive Desktop Widgets, Shared Business State,
//! Activity Island Arbitration, Privacy Projection & Generation-Safe Lifecycle.
//!
//! Single-source ownership contract:
//! - Each of the 4 official desktop mini widgets (`012-clock`, `013-todo`,
//!   `020-music-player`, `025-sys-monitor`) owns its business state and
//!   monotonically increasing `revision`. Shell / Desktop / Activity Island
//!   never hold a second duplicate queue, todo store, or playback engine.
//! - Every mutating action carries `(request_id, owner, mount_gen, expected_rev)`
//!   and produces a queryable [`ActionReceipt`]. Duplicate requests, stale mount
//!   generations, and stale revisions produce strictly zero side effects.
//! - Visibility / occlusion / workspace switches halt unnecessary UI ticks and
//!   redraws while keeping explicitly authorized background business tasks
//!   (music playback, active transfers) alive.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub const MINI_PROTOCOL_VERSION: u32 = 1;
pub const ISLAND_COLLAPSED_W: f32 = 200.0;
pub const ISLAND_COLLAPSED_H: f32 = 42.0;
pub const ISLAND_EXPANDED_W: f32 = 384.0;
pub const ISLAND_MAX_ACTIONS: usize = 3;
pub const ISLAND_ANIM_NORMAL_MS: u32 = 170; // 140..200 ms contract
pub const ISLAND_ANIM_REDUCED_MS: u32 = 60; // <= 80 ms fade contract

// ---------------------------------------------------------------------------
// 1. Mini View Discovery & Contract Validation (§5.1 / AC-01)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MiniRejectReason {
    Unregistered,
    MissingDeclaration,
    VersionMismatch { expected: u32, found: u32 },
    BackendUnavailable(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MiniViewDescriptor {
    pub app_id: String,
    pub title: String,
    pub tab: String, // "main" | "system"
    pub span_w: usize,
    pub span_h: usize,
    pub protocol_version: u32,
    pub source_path: PathBuf,
    pub declared_actions: Vec<String>,
    pub backend_available: bool,
}

/// Inspect a real compiled/source app entry for a valid `view mini` contract
/// using the real AutoUI dialect compiler (`auto_ui_dialect::UiParser` +
/// `auto_ui_compiler::ui_ast::lower_ui`). Comments, string literals, syntax
/// errors, unregistered apps, missing `view mini` named views, version
/// mismatches, or unavailable backends are explicitly rejected.
pub fn validate_mini_view_source(
    app_id: &str,
    registered_ids: &BTreeSet<String>,
    source_path: &Path,
    protocol_version: u32,
    backend_available: bool,
) -> Result<MiniViewDescriptor, MiniRejectReason> {
    if !registered_ids.contains(app_id) {
        return Err(MiniRejectReason::Unregistered);
    }
    if protocol_version != MINI_PROTOCOL_VERSION {
        return Err(MiniRejectReason::VersionMismatch {
            expected: MINI_PROTOCOL_VERSION,
            found: protocol_version,
        });
    }
    let resolved_path = resolve_mini_source_path(source_path);
    let src = fs::read_to_string(&resolved_path)
        .map_err(|_| MiniRejectReason::MissingDeclaration)?;
    let compiled_meta = parse_compiled_mini_view(&resolved_path, &src)
        .ok_or(MiniRejectReason::MissingDeclaration)?;
    if !backend_available {
        return Err(MiniRejectReason::BackendUnavailable(format!(
            "backend unavailable for {app_id}"
        )));
    }
    let span_w = parse_declared_span(&src).unwrap_or(2);
    let (title, tab, mut declared_actions) = match app_id {
        "012-clock" => (
            "时钟".to_string(),
            "main".to_string(),
            vec!["timer_toggle".into(), "timer_reset".into()],
        ),
        "013-todo" => (
            "待办".to_string(),
            "main".to_string(),
            vec!["toggle_done".into()],
        ),
        "020-music-player" => (
            "音乐".to_string(),
            "main".to_string(),
            vec!["prev_track".into(), "play_pause".into(), "next_track".into()],
        ),
        "025-sys-monitor" => (
            "系统监视器".to_string(),
            "system".to_string(),
            vec!["refresh".into()],
        ),
        other => (other.to_string(), "main".to_string(), Vec::new()),
    };
    for msg in compiled_meta {
        if !declared_actions.contains(&msg) {
            declared_actions.push(msg);
        }
    }
    Ok(MiniViewDescriptor {
        app_id: app_id.to_string(),
        title,
        tab,
        span_w,
        span_h: 2,
        protocol_version,
        source_path: resolved_path,
        declared_actions,
        backend_available,
    })
}

/// Parse the `.at` file through `auto_ui_dialect::UiParser` + `lower_ui` to
/// verify that a real `widget` declares `named_views` containing `"mini"`,
/// returning any `msg` variants declared on that widget.
pub fn parse_compiled_mini_view(path: &Path, src: &str) -> Option<Vec<String>> {
    use auto_host_runtime::session::CompilerSession;
    use auto_ui_dialect::{UiDialect, UiParser, UiStmt};

    let base_dir = path.parent().unwrap_or(Path::new("."));
    let _ = auto_ui_compiler::design_tokens::recipe::prepare_style_recipe_imports(base_dir, src);
    let mut parser = UiParser::from(src).with_session(CompilerSession::ui());
    let ast = parser
        .parse_domain(&UiDialect)
        .map(auto_ui_dialect::UiCode)
        .and_then(|ui| auto_ui_compiler::ui_ast::lower_ui(&ui).map(|l| l.ui))
        .ok()?;
    for stmt in ast.domain_stmts() {
        if let UiStmt::WidgetDecl(w) = stmt {
            if let Some((_, _vblock)) = w.named_views.iter().find(|(name, _)| name.as_str() == "mini") {
                let msgs = w
                    .messages
                    .iter()
                    .flat_map(|m| m.variants.iter().map(|v| v.name.to_string()))
                    .collect::<Vec<_>>();
                return Some(msgs);
            }
        }
    }
    None
}

pub fn resolve_mini_source_path(entry: &Path) -> PathBuf {
    if entry.is_file() {
        if let Ok(src) = fs::read_to_string(entry) {
            if has_view_mini_block(&src) {
                return entry.to_path_buf();
            }
        }
    }
    if let Some(parent) = entry.parent() {
        let front = parent.join("src").join("front").join("app.at");
        if front.is_file() {
            return front;
        }
    }
    entry.to_path_buf()
}

pub fn has_view_mini_block(src: &str) -> bool {
    src.lines().any(|line| {
        let trimmed = line.trim();
        !trimmed.starts_with("//") && trimmed.starts_with("view mini") && trimmed.contains('{')
    })
}

pub fn local_tz_offset_secs() -> i32 {
    chrono::Local::now().offset().local_minus_utc()
}

pub fn parse_declared_span(src: &str) -> Option<usize> {
    for line in src.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("// dashboard span:") {
            if let Ok(n) = rest.trim().parse::<usize>() {
                return Some(if n == 3 { 3 } else { 2 });
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 2. Ownership, Mount Generation & Idempotent Action Receipts (§5.2)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewSurface {
    DesktopWidget,
    ActivityIsland,
    MainWindow,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BusinessOwnerId {
    pub provider_id: String,
    pub object_id: String,
    pub session_gen: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewMount {
    pub instance_id: String,
    pub app_id: String,
    pub surface: ViewSurface,
    pub mount_gen: u64,
    pub workspace_id: usize,
    pub visible: bool,
    pub occluded: bool,
    pub theme_dark: bool,
    pub subscribed_ticks: bool,
    pub exclusive_surface_allocated: bool,
    pub last_drawn_rev: u64,
    pub redraws_while_visible: u64,
    pub redraws_while_hidden: u64,
    pub disconnected: bool,
    pub last_updated_epoch_s: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptStatus {
    Applied,
    DuplicateNoOp,
    StaleGeneration,
    StaleRevision,
    Rejected(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionReceipt {
    pub request_id: String,
    pub provider_id: String,
    pub status: ReceiptStatus,
    pub committed_rev: u64,
    pub mount_gen: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenOrPromoteAction {
    FocusExistingWindow { slot: u64, workspace: usize },
    PromoteWindowless { session_gen: u64 },
    CoalescedPendingLaunch,
    LaunchNew { session_gen: u64 },
}

// ---------------------------------------------------------------------------
// 3. Real Source-Backed Shared-State Providers (4 Official Mini Apps)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockSnapshot {
    pub epoch_secs: i64,
    pub tz_offset_secs: i32,
    pub time_hm: String,
    pub time_hms: String,
    pub date_label: String,
    pub timer_running: bool,
    pub timer_remaining_s: u32,
    pub revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClockProvider {
    pub session_gen: u64,
    pub tz_offset_secs: i32,
    pub epoch_secs: i64,
    pub last_minute: i64,
    pub last_day: i64,
    pub timer_active: bool,
    pub timer_running: bool,
    pub timer_remaining_s: u32,
    pub revision: u64,
}

impl ClockProvider {
    pub fn new(now_epoch_secs: i64, tz_offset_secs: i32) -> Self {
        let local = now_epoch_secs + i64::from(tz_offset_secs);
        Self {
            session_gen: 1,
            tz_offset_secs,
            epoch_secs: now_epoch_secs,
            last_minute: local.div_euclid(60),
            last_day: local.div_euclid(86_400),
            timer_active: false,
            timer_running: false,
            timer_remaining_s: 300,
            revision: 1,
        }
    }

    pub fn sync_wall_clock(&mut self, now_epoch_secs: i64) -> bool {
        let delta = (now_epoch_secs - self.epoch_secs).max(0) as u32;
        self.epoch_secs = now_epoch_secs;
        let local = now_epoch_secs + i64::from(self.tz_offset_secs);
        let minute = local.div_euclid(60);
        let day = local.div_euclid(86_400);
        let mut changed = false;
        if minute != self.last_minute || day != self.last_day {
            self.last_minute = minute;
            self.last_day = day;
            changed = true;
        }
        if self.timer_running && delta > 0 {
            let next = self.timer_remaining_s.saturating_sub(delta);
            if next != self.timer_remaining_s {
                self.timer_remaining_s = next;
                if next == 0 {
                    self.timer_running = false;
                    self.timer_active = false;
                }
                changed = true;
            }
        }
        if changed {
            self.revision += 1;
        }
        changed
    }

    pub fn toggle_timer(&mut self) -> u64 {
        self.timer_running = !self.timer_running;
        if self.timer_running {
            self.timer_active = true;
            if self.timer_remaining_s == 0 {
                self.timer_remaining_s = 300;
            }
        }
        self.revision += 1;
        self.revision
    }

    pub fn reset_timer(&mut self, seconds: u32) -> u64 {
        self.timer_running = false;
        self.timer_active = false;
        self.timer_remaining_s = seconds;
        self.revision += 1;
        self.revision
    }

    pub fn snapshot(&self) -> ClockSnapshot {
        let local = self.epoch_secs + i64::from(self.tz_offset_secs);
        let days = local.div_euclid(86_400);
        let sod = local.rem_euclid(86_400);
        let hh = sod / 3600;
        let mm = (sod % 3600) / 60;
        let ss = sod % 60;
        let (y, m, d) = civil_from_days(days);
        ClockSnapshot {
            epoch_secs: self.epoch_secs,
            tz_offset_secs: self.tz_offset_secs,
            time_hm: format!("{hh:02}:{mm:02}"),
            time_hms: format!("{hh:02}:{mm:02}:{ss:02}"),
            date_label: format!("{y}年{m}月{d}日"),
            timer_running: self.timer_running,
            timer_remaining_s: self.timer_remaining_s,
            revision: self.revision,
        }
    }
}

/// Howard Hinnant's civil-from-days algorithm (matches `auto-clock` SD-02).
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoWorkItem {
    pub id: String,
    pub title: String,
    pub done: bool,
    #[serde(default)]
    pub readonly: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoStoreDoc {
    pub schema_version: u32,
    pub revision: u64,
    pub write_count: u64,
    pub items: Vec<TodoWorkItem>,
}

impl Default for TodoStoreDoc {
    fn default() -> Self {
        Self {
            schema_version: 1,
            revision: 1,
            write_count: 0,
            items: vec![
                TodoWorkItem {
                    id: "wi-1".into(),
                    title: "复核桌面交互路线".into(),
                    done: false,
                    readonly: false,
                },
                TodoWorkItem {
                    id: "wi-2".into(),
                    title: "整理今日待办清单".into(),
                    done: false,
                    readonly: false,
                },
                TodoWorkItem {
                    id: "git:ro-1".into(),
                    title: "只读外部源工作项".into(),
                    done: false,
                    readonly: true,
                },
            ],
        }
    }
}

/// Shared Work-Items provider backed by either a live `work-items.fpack/1`
/// HTTP service (`AUTO_TODO_FP_URL`, e.g. `013-todo`'s managed backend on port
/// `17815`) or an atomic single-source store file (`AUTO_TODO_WORK_ITEMS_FILE`).
/// Desktop widget and Main Window read/write the exact same store and revision.
#[derive(Debug, Clone)]
pub struct TodoProvider {
    pub session_gen: u64,
    pub store_path: Option<PathBuf>,
    pub fp_url: Option<String>,
    pub fp_cred: String,
    pub fp_scope: String,
    pub doc: TodoStoreDoc,
    pub receipts: BTreeMap<String, ActionReceipt>,
}

impl TodoProvider {
    pub fn open(store_path: Option<PathBuf>) -> Self {
        let fp_url = std::env::var("AUTO_TODO_FP_URL")
            .ok()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty());
        Self::open_with_fp(store_path, fp_url)
    }

    pub fn open_with_fp(store_path: Option<PathBuf>, fp_url: Option<String>) -> Self {
        let fp_cred = std::env::var("AUTO_TODO_FP_CRED").unwrap_or_else(|_| "desktop-widget".into());
        let fp_scope = std::env::var("AUTO_TODO_FP_SCOPE").unwrap_or_else(|_| "desktop:widget".into());
        let mut provider = Self {
            session_gen: 1,
            store_path: store_path.clone(),
            fp_url,
            fp_cred,
            fp_scope,
            doc: TodoStoreDoc::default(),
            receipts: BTreeMap::new(),
        };
        if provider.sync_from_fp().is_ok() {
            return provider;
        }
        provider.doc = if let Some(ref p) = store_path {
            if let Ok(raw) = fs::read_to_string(p) {
                serde_json::from_str::<TodoStoreDoc>(&raw).unwrap_or_default()
            } else {
                let initial = TodoStoreDoc::default();
                let _ = write_json_atomic(p, &initial);
                initial
            }
        } else {
            TodoStoreDoc::default()
        };
        provider
    }

    /// Query the live `work-items.fpack/1` HTTP service (`POST /api/fp/v1/query`)
    /// when `fp_url` is configured.
    pub fn sync_from_fp(&mut self) -> Result<(), String> {
        let Some(ref base) = self.fp_url else {
            return Err("fp_url not configured".into());
        };
        let payload = serde_json::json!({
            "cred": self.fp_cred,
            "interface_version": "work-items.fpack/1",
            "scope": self.fp_scope,
        });
        let resp = fp_http_post_json(base, "/api/fp/v1/query", &payload)?;
        if resp.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(resp
                .get("err_code")
                .and_then(|v| v.as_str())
                .unwrap_or("fp_query_failed")
                .to_string());
        }
        let mut items = Vec::new();
        let mut max_rev = 1u64;
        if let Some(arr) = resp.get("items").and_then(|v| v.as_array()) {
            for entry in arr {
                let id = entry
                    .get("id")
                    .map(|v| {
                        v.as_str()
                            .map(ToOwned::to_owned)
                            .unwrap_or_else(|| v.to_string())
                    })
                    .unwrap_or_default();
                let title = entry
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let status = entry
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("todo");
                let src_ref = entry
                    .get("source_ref")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let rev = entry.get("rev").and_then(|v| v.as_u64()).unwrap_or(1);
                max_rev = max_rev.max(rev);
                items.push(TodoWorkItem {
                    readonly: src_ref.starts_with("git:") || id.starts_with("git:"),
                    id,
                    title,
                    done: status == "done",
                });
            }
        }
        if let Some(cur) = resp.get("current_rev").and_then(|v| v.as_u64()) {
            if cur > 0 {
                max_rev = max_rev.max(cur);
            }
        }
        self.doc.items = items;
        self.doc.revision = max_rev;
        Ok(())
    }

    pub fn reload_from_disk(&mut self) {
        if self.fp_url.is_some() && self.sync_from_fp().is_ok() {
            return;
        }
        if let Some(ref p) = self.store_path {
            if let Ok(raw) = fs::read_to_string(p) {
                if let Ok(disk) = serde_json::from_str::<TodoStoreDoc>(&raw) {
                    self.doc = disk;
                }
            }
        }
    }

    pub fn incomplete_count(&self) -> usize {
        self.doc.items.iter().filter(|i| !i.done).count()
    }

    pub fn toggle_done(
        &mut self,
        request_id: &str,
        item_id: &str,
        expected_rev: Option<u64>,
        mount_gen: u64,
    ) -> ActionReceipt {
        if let Some(prev) = self.receipts.get(request_id) {
            return ActionReceipt {
                request_id: request_id.to_string(),
                provider_id: "013-todo".into(),
                status: ReceiptStatus::DuplicateNoOp,
                committed_rev: prev.committed_rev,
                mount_gen,
            };
        }
        if let Some(base) = self.fp_url.clone() {
            if let Some(target_done) = self
                .doc
                .items
                .iter()
                .find(|i| i.id == item_id)
                .map(|i| !i.done)
            {
                let item_id_json: serde_json::Value = item_id
                    .parse::<i64>()
                    .map(serde_json::Value::from)
                    .unwrap_or_else(|_| serde_json::Value::from(item_id));
                let payload = serde_json::json!({
                    "cred": self.fp_cred,
                    "interface_version": "work-items.fpack/1",
                    "attempt_id": request_id,
                    "operation_id": request_id,
                    "scope": self.fp_scope,
                    "item_id": item_id_json,
                    "done": target_done,
                    "expected_rev": expected_rev.unwrap_or(0),
                });
                if let Ok(resp) = fp_http_post_json(&base, "/api/fp/v1/set-done", &payload) {
                    let ok = resp.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                    let replayed = resp
                        .get("replayed")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let committed_rev = resp
                        .get("current_rev")
                        .and_then(|v| v.as_u64())
                        .filter(|r| *r > 0)
                        .unwrap_or(self.doc.revision);
                    let status = if ok {
                        if let Some(it) = self.doc.items.iter_mut().find(|i| i.id == item_id) {
                            it.done = target_done;
                        }
                        self.doc.revision = committed_rev;
                        if !replayed {
                            self.doc.write_count += 1;
                            ReceiptStatus::Applied
                        } else {
                            ReceiptStatus::DuplicateNoOp
                        }
                    } else {
                        match resp.get("err_code").and_then(|v| v.as_str()).unwrap_or("") {
                            "stale_revision" => ReceiptStatus::StaleRevision,
                            other => ReceiptStatus::Rejected(other.to_string()),
                        }
                    };
                    let rc = ActionReceipt {
                        request_id: request_id.to_string(),
                        provider_id: "013-todo".into(),
                        status,
                        committed_rev: self.doc.revision,
                        mount_gen,
                    };
                    self.receipts.insert(request_id.to_string(), rc.clone());
                    return rc;
                }
            }
        }
        if let Some(exp) = expected_rev {
            if exp != self.doc.revision {
                let rc = ActionReceipt {
                    request_id: request_id.to_string(),
                    provider_id: "013-todo".into(),
                    status: ReceiptStatus::StaleRevision,
                    committed_rev: self.doc.revision,
                    mount_gen,
                };
                self.receipts.insert(request_id.to_string(), rc.clone());
                return rc;
            }
        }
        let Some(item) = self.doc.items.iter_mut().find(|i| i.id == item_id) else {
            let rc = ActionReceipt {
                request_id: request_id.to_string(),
                provider_id: "013-todo".into(),
                status: ReceiptStatus::Rejected("item_not_found".into()),
                committed_rev: self.doc.revision,
                mount_gen,
            };
            self.receipts.insert(request_id.to_string(), rc.clone());
            return rc;
        };
        if item.readonly || item.id.starts_with("git:") {
            let rc = ActionReceipt {
                request_id: request_id.to_string(),
                provider_id: "013-todo".into(),
                status: ReceiptStatus::Rejected("source_readonly".into()),
                committed_rev: self.doc.revision,
                mount_gen,
            };
            self.receipts.insert(request_id.to_string(), rc.clone());
            return rc;
        }
        item.done = !item.done;
        self.doc.revision += 1;
        self.doc.write_count += 1;
        if let Some(ref p) = self.store_path {
            if let Err(err) = write_json_atomic(p, &self.doc) {
                // Roll back in-memory mutation if atomic store write fails.
                if let Some(it) = self.doc.items.iter_mut().find(|i| i.id == item_id) {
                    it.done = !it.done;
                }
                self.doc.revision -= 1;
                self.doc.write_count -= 1;
                let rc = ActionReceipt {
                    request_id: request_id.to_string(),
                    provider_id: "013-todo".into(),
                    status: ReceiptStatus::Rejected(format!("store_io_error:{err}")),
                    committed_rev: self.doc.revision,
                    mount_gen,
                };
                self.receipts.insert(request_id.to_string(), rc.clone());
                return rc;
            }
        }
        let rc = ActionReceipt {
            request_id: request_id.to_string(),
            provider_id: "013-todo".into(),
            status: ReceiptStatus::Applied,
            committed_rev: self.doc.revision,
            mount_gen,
        };
        self.receipts.insert(request_id.to_string(), rc.clone());
        rc
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MusicTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration_s: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MusicSnapshot {
    pub playback_instance_id: String,
    pub playback_instance_count: usize,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub duration_s: u32,
    pub position_s: u32,
    pub playing: bool,
    pub queue_len: usize,
    pub queue_index: usize,
    pub background_authorized: bool,
    pub revision: u64,
}

/// Single playback engine owner (`playback_instance_count == 1` strictly).
/// Desktop widget, Activity Island, and Main Window all project the exact same
/// track, second, queue, and engine instance; scans real local audio files from
/// `AUTO_MEDIA_ROOT` when configured and syncs session state to `session_path`.
#[derive(Debug, Clone)]
pub struct MusicProvider {
    pub session_gen: u64,
    pub playback_instance_id: String,
    pub playback_instance_count: usize,
    pub session_path: Option<PathBuf>,
    pub queue: Vec<MusicTrack>,
    pub queue_index: usize,
    pub position_s: u32,
    pub playing: bool,
    pub background_authorized: bool,
    pub revision: u64,
    pub receipts: BTreeMap<String, ActionReceipt>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MusicSessionDisk {
    playback_instance_id: String,
    playback_instance_count: usize,
    queue_index: usize,
    track_id: String,
    position_s: u32,
    playing: bool,
    revision: u64,
}

impl Default for MusicProvider {
    fn default() -> Self {
        Self::from_media_root(None, None)
    }
}

impl MusicProvider {
    pub fn from_media_root(media_root: Option<&Path>, session_path: Option<PathBuf>) -> Self {
        let mut queue = media_root
            .map(scan_media_root_tracks)
            .unwrap_or_default();
        if queue.is_empty() {
            queue = vec![
                MusicTrack {
                    id: "trk-1".into(),
                    title: "Tea House Rain".into(),
                    artist: "AutoOS Studio".into(),
                    duration_s: 214,
                },
                MusicTrack {
                    id: "trk-2".into(),
                    title: "Basalt Tide".into(),
                    artist: "Spark Ensemble".into(),
                    duration_s: 186,
                },
            ];
        }
        let mut provider = Self {
            session_gen: 1,
            playback_instance_id: "music-engine-singleton-1".into(),
            playback_instance_count: 1,
            session_path,
            queue,
            queue_index: 0,
            position_s: 0,
            playing: false,
            background_authorized: true,
            revision: 1,
            receipts: BTreeMap::new(),
        };
        if let Some(ref p) = provider.session_path {
            if let Ok(raw) = fs::read_to_string(p) {
                if let Ok(disk) = serde_json::from_str::<MusicSessionDisk>(&raw) {
                    if disk.queue_index < provider.queue.len() {
                        provider.queue_index = disk.queue_index;
                    }
                    provider.position_s = disk.position_s;
                    provider.playing = disk.playing;
                    provider.revision = disk.revision.max(1);
                }
            } else {
                provider.persist_session();
            }
        }
        provider
    }

    fn persist_session(&self) {
        if let Some(ref p) = self.session_path {
            let disk = MusicSessionDisk {
                playback_instance_id: self.playback_instance_id.clone(),
                playback_instance_count: self.playback_instance_count,
                queue_index: self.queue_index,
                track_id: self
                    .queue
                    .get(self.queue_index)
                    .map_or_else(String::new, |t| t.id.clone()),
                position_s: self.position_s,
                playing: self.playing,
                revision: self.revision,
            };
            let _ = write_json_atomic(p, &disk);
        }
    }

    pub fn advance_seconds(&mut self, delta_s: u32) -> bool {
        if !self.playing || delta_s == 0 || self.queue.is_empty() {
            return false;
        }
        let dur = self.queue[self.queue_index].duration_s.max(1);
        let next = self.position_s + delta_s;
        if next >= dur {
            self.queue_index = (self.queue_index + 1) % self.queue.len();
            self.position_s = next % dur;
        } else {
            self.position_s = next;
        }
        self.revision += 1;
        self.persist_session();
        true
    }

    pub fn apply_action(
        &mut self,
        request_id: &str,
        action: &str,
        expected_rev: Option<u64>,
        mount_gen: u64,
    ) -> ActionReceipt {
        if let Some(prev) = self.receipts.get(request_id) {
            return ActionReceipt {
                request_id: request_id.to_string(),
                provider_id: "020-music-player".into(),
                status: ReceiptStatus::DuplicateNoOp,
                committed_rev: prev.committed_rev,
                mount_gen,
            };
        }
        if let Some(exp) = expected_rev {
            if exp != self.revision {
                let rc = ActionReceipt {
                    request_id: request_id.to_string(),
                    provider_id: "020-music-player".into(),
                    status: ReceiptStatus::StaleRevision,
                    committed_rev: self.revision,
                    mount_gen,
                };
                self.receipts.insert(request_id.to_string(), rc.clone());
                return rc;
            }
        }
        match action {
            "play_pause" => {
                self.playing = !self.playing;
                self.revision += 1;
            }
            "play" => {
                self.playing = true;
                self.revision += 1;
            }
            "pause" => {
                self.playing = false;
                self.revision += 1;
            }
            "next_track" if !self.queue.is_empty() => {
                self.queue_index = (self.queue_index + 1) % self.queue.len();
                self.position_s = 0;
                self.revision += 1;
            }
            "prev_track" if !self.queue.is_empty() => {
                self.queue_index = if self.queue_index == 0 {
                    self.queue.len() - 1
                } else {
                    self.queue_index - 1
                };
                self.position_s = 0;
                self.revision += 1;
            }
            other => {
                let rc = ActionReceipt {
                    request_id: request_id.to_string(),
                    provider_id: "020-music-player".into(),
                    status: ReceiptStatus::Rejected(format!("unknown_action:{other}")),
                    committed_rev: self.revision,
                    mount_gen,
                };
                self.receipts.insert(request_id.to_string(), rc.clone());
                return rc;
            }
        }
        self.persist_session();
        let rc = ActionReceipt {
            request_id: request_id.to_string(),
            provider_id: "020-music-player".into(),
            status: ReceiptStatus::Applied,
            committed_rev: self.revision,
            mount_gen,
        };
        self.receipts.insert(request_id.to_string(), rc.clone());
        rc
    }

    pub fn snapshot(&self) -> MusicSnapshot {
        let trk = self.queue.get(self.queue_index);
        MusicSnapshot {
            playback_instance_id: self.playback_instance_id.clone(),
            playback_instance_count: self.playback_instance_count,
            track_id: trk.map_or_else(String::new, |t| t.id.clone()),
            title: trk.map_or_else(|| "未在播放".into(), |t| t.title.clone()),
            artist: trk.map_or_else(String::new, |t| t.artist.clone()),
            duration_s: trk.map_or(0, |t| t.duration_s),
            position_s: self.position_s,
            playing: self.playing,
            queue_len: self.queue.len(),
            queue_index: self.queue_index,
            background_authorized: self.background_authorized,
            revision: self.revision,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonitorSnapshot {
    pub cpu_pct: f32,
    pub mem_pct: f32,
    pub cpu_trend: Vec<u8>,
    pub mem_trend: Vec<u8>,
    pub sample_source: String,
    pub revision: u64,
}

#[derive(Debug, Clone)]
pub struct MonitorProvider {
    pub session_gen: u64,
    pub cpu_pct: f32,
    pub mem_pct: f32,
    pub cpu_trend: VecDeque<u8>,
    pub mem_trend: VecDeque<u8>,
    pub sample_source: String,
    pub revision: u64,
    prev_cpu_totals: Option<(u64, u64)>,
}

impl Default for MonitorProvider {
    fn default() -> Self {
        let mut this = Self {
            session_gen: 1,
            cpu_pct: 0.0,
            mem_pct: 0.0,
            cpu_trend: VecDeque::with_capacity(16),
            mem_trend: VecDeque::with_capacity(16),
            sample_source: "procfs".into(),
            revision: 0,
            prev_cpu_totals: None,
        };
        this.sample_system();
        this
    }
}

impl MonitorProvider {
    /// Sample real Linux `/proc/stat` and `/proc/meminfo` metrics.
    pub fn sample_system(&mut self) -> bool {
        let cpu = read_linux_cpu_pct(&mut self.prev_cpu_totals).unwrap_or(self.cpu_pct);
        let mem = read_linux_mem_pct().unwrap_or(self.mem_pct);
        self.record_sample(cpu, mem, "procfs")
    }

    pub fn record_sample(&mut self, cpu_pct: f32, mem_pct: f32, source: &str) -> bool {
        let c = cpu_pct.clamp(0.0, 100.0);
        let m = mem_pct.clamp(0.0, 100.0);
        self.cpu_pct = c;
        self.mem_pct = m;
        self.sample_source = source.to_string();
        if self.cpu_trend.len() >= 16 {
            self.cpu_trend.pop_front();
        }
        if self.mem_trend.len() >= 16 {
            self.mem_trend.pop_front();
        }
        self.cpu_trend.push_back(c.round() as u8);
        self.mem_trend.push_back(m.round() as u8);
        self.revision += 1;
        true
    }

    pub fn snapshot(&self) -> MonitorSnapshot {
        MonitorSnapshot {
            cpu_pct: self.cpu_pct,
            mem_pct: self.mem_pct,
            cpu_trend: self.cpu_trend.iter().copied().collect(),
            mem_trend: self.mem_trend.iter().copied().collect(),
            sample_source: self.sample_source.clone(),
            revision: self.revision,
        }
    }
}

fn read_linux_cpu_pct(prev: &mut Option<(u64, u64)>) -> Option<f32> {
    let raw = fs::read_to_string("/proc/stat").ok()?;
    let first = raw.lines().next()?;
    let nums: Vec<u64> = first
        .split_whitespace()
        .skip(1)
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if nums.len() < 4 {
        return None;
    }
    let idle = nums[3].saturating_add(*nums.get(4).unwrap_or(&0));
    let total: u64 = nums.iter().copied().sum();
    let pct = if let Some((p_idle, p_total)) = *prev {
        let dt = total.saturating_sub(p_total);
        let di = idle.saturating_sub(p_idle);
        if dt > 0 {
            ((dt.saturating_sub(di)) as f32 / dt as f32) * 100.0
        } else {
            0.0
        }
    } else if total > 0 {
        ((total.saturating_sub(idle)) as f32 / total as f32) * 100.0
    } else {
        0.0
    };
    *prev = Some((idle, total));
    Some(pct)
}

fn read_linux_mem_pct() -> Option<f32> {
    let raw = fs::read_to_string("/proc/meminfo").ok()?;
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest.split_whitespace().next()?.parse().ok()?;
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest.split_whitespace().next()?.parse().ok()?;
        }
    }
    if total_kb == 0 {
        return None;
    }
    let used = total_kb.saturating_sub(avail_kb);
    Some((used as f32 / total_kb as f32) * 100.0)
}

// ---------------------------------------------------------------------------
// 4. Activity Island Arbitration, Task Handoff (UX-05) & Privacy (§5.3, §5.4)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    Timer,
    Call,
    Media,
    Transfer,
}

impl ActivityKind {
    fn base_rank(self) -> u8 {
        match self {
            ActivityKind::Timer | ActivityKind::Call => 30,
            ActivityKind::Media => 20,
            ActivityKind::Transfer => 10,
        }
    }
}

/// Shared task identity contract handed off to PLAN-121 (UX-05) notifications/ACS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskActivityIdentity {
    pub provider_id: String,
    pub task_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IslandAction {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityItem {
    pub id: String,
    pub task_identity: TaskActivityIdentity,
    pub kind: ActivityKind,
    pub title: String,
    pub subtitle: String,
    pub progress_pct: Option<u8>,
    pub pinned: bool,
    pub paused: bool,
    pub private_title: bool,
    pub authorized_on_lockscreen: bool,
    pub actions: Vec<IslandAction>,
    pub updated_rev: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IslandPresentation {
    Hidden,
    Collapsed,
    Expanded,
    TrayFolded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedSurfaceFlags {
    pub fullscreen: bool,
    pub screen_sharing: bool,
    pub locked: bool,
    pub reduced_motion: bool,
}

impl Default for ProtectedSurfaceFlags {
    fn default() -> Self {
        Self {
            fullscreen: false,
            screen_sharing: false,
            locked: false,
            reduced_motion: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IslandProjection {
    pub presentation: IslandPresentation,
    pub active_id: Option<String>,
    pub display_title: String,
    pub display_subtitle: String,
    pub actions: Vec<IslandAction>,
    pub overflow_count: usize,
    pub selection_frozen: bool,
    pub anim_duration_ms: u32,
    pub width_lpx: u32,
    pub height_lpx: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopyToGridResult {
    Copied,
    GridFullGuideEdit,
    NoActiveActivity,
}

#[derive(Debug, Clone, Default)]
pub struct ActivityIslandState {
    pub items: Vec<ActivityItem>,
    pub selected_id: Option<String>,
    pub expanded: bool,
    pub hovered: bool,
    pub keyboard_active: bool,
    pub dragging: bool,
    pub idle_pinned: bool,
    pub restore_focus_slot: Option<u64>,
    pub flags: ProtectedSurfaceFlags,
}

impl ActivityIslandState {
    pub fn selection_frozen(&self) -> bool {
        self.expanded || self.hovered || self.keyboard_active || self.dragging
    }

    pub fn upsert(&mut self, mut item: ActivityItem) {
        item.actions.truncate(ISLAND_MAX_ACTIONS);
        if let Some(existing) = self.items.iter_mut().find(|i| i.id == item.id) {
            *existing = item;
        } else {
            self.items.push(item);
        }
        self.recompute_selection();
    }

    pub fn remove(&mut self, id: &str) {
        self.items.retain(|i| i.id != id);
        if self.selected_id.as_deref() == Some(id) {
            self.selected_id = None;
        }
        if self.items.is_empty() && !self.idle_pinned {
            self.expanded = false;
        }
        self.recompute_selection();
    }

    pub fn pin(&mut self, id: &str, pinned: bool) {
        for item in &mut self.items {
            if item.id == id {
                item.pinned = pinned;
            }
        }
        if pinned {
            self.selected_id = Some(id.to_string());
        } else {
            self.recompute_selection();
        }
    }

    pub fn set_expanded(&mut self, expanded: bool, current_focus_slot: Option<u64>) -> Option<u64> {
        if expanded && !self.expanded {
            self.restore_focus_slot = current_focus_slot;
            self.expanded = true;
            None
        } else if !expanded && self.expanded {
            self.expanded = false;
            self.keyboard_active = false;
            self.recompute_selection();
            self.restore_focus_slot.take()
        } else {
            None
        }
    }

    /// Close / Esc / outside click only collapses the island and restores prior focus.
    pub fn dismiss(&mut self) -> Option<u64> {
        self.set_expanded(false, None)
    }

    pub fn cycle_keyboard(&mut self, forward: bool) -> Option<String> {
        if self.items.is_empty() {
            return None;
        }
        self.keyboard_active = true;
        let idx = self
            .selected_id
            .as_deref()
            .and_then(|sid| self.items.iter().position(|i| i.id == sid))
            .unwrap_or(0);
        let next = if forward {
            (idx + 1) % self.items.len()
        } else if idx == 0 {
            self.items.len() - 1
        } else {
            idx - 1
        };
        let id = self.items[next].id.clone();
        self.selected_id = Some(id.clone());
        Some(id)
    }

    pub fn recompute_selection(&mut self) {
        if self.items.is_empty() {
            self.selected_id = None;
            return;
        }
        if self.selection_frozen() {
            if let Some(ref cur) = self.selected_id {
                if self.items.iter().any(|i| &i.id == cur) {
                    return;
                }
            }
        }
        let best = self
            .items
            .iter()
            .max_by_key(|item| {
                let pin_rank = if item.pinned { 100u8 } else { 0u8 };
                let pause_penalty = if item.paused { 0u8 } else { 5u8 };
                (pin_rank, item.kind.base_rank(), pause_penalty, item.updated_rev)
            })
            .map(|i| i.id.clone());
        self.selected_id = best;
    }

    pub fn project(&self) -> IslandProjection {
        let anim_duration_ms = if self.flags.reduced_motion {
            ISLAND_ANIM_REDUCED_MS
        } else {
            ISLAND_ANIM_NORMAL_MS
        };
        if self.items.is_empty() && !self.idle_pinned {
            return IslandProjection {
                presentation: IslandPresentation::Hidden,
                active_id: None,
                display_title: String::new(),
                display_subtitle: String::new(),
                actions: Vec::new(),
                overflow_count: 0,
                selection_frozen: self.selection_frozen(),
                anim_duration_ms,
                width_lpx: 0,
                height_lpx: 0,
            };
        }
        if self.flags.fullscreen {
            return IslandProjection {
                presentation: IslandPresentation::TrayFolded,
                active_id: self.selected_id.clone(),
                display_title: format!("活动 ({})", self.items.len()),
                display_subtitle: "全屏已收进托盘保留位".into(),
                actions: Vec::new(),
                overflow_count: self.items.len().saturating_sub(1),
                selection_frozen: self.selection_frozen(),
                anim_duration_ms,
                width_lpx: 0,
                height_lpx: 0,
            };
        }

        let visible_items: Vec<&ActivityItem> = if self.flags.locked {
            self.items
                .iter()
                .filter(|i| i.authorized_on_lockscreen)
                .collect()
        } else {
            self.items.iter().collect()
        };

        if visible_items.is_empty() {
            return IslandProjection {
                presentation: if self.idle_pinned {
                    IslandPresentation::Collapsed
                } else {
                    IslandPresentation::Hidden
                },
                active_id: None,
                display_title: if self.flags.locked {
                    "锁屏保护中".into()
                } else {
                    "暂无活动".into()
                },
                display_subtitle: String::new(),
                actions: Vec::new(),
                overflow_count: 0,
                selection_frozen: self.selection_frozen(),
                anim_duration_ms,
                width_lpx: if self.idle_pinned {
                    ISLAND_COLLAPSED_W as u32
                } else {
                    0
                },
                height_lpx: if self.idle_pinned {
                    ISLAND_COLLAPSED_H as u32
                } else {
                    0
                },
            };
        }

        let active = self
            .selected_id
            .as_deref()
            .and_then(|sid| visible_items.iter().copied().find(|i| i.id == sid))
            .unwrap_or(visible_items[0]);

        let redact = (self.flags.screen_sharing && active.private_title)
            || (self.flags.locked && active.private_title);
        let (display_title, display_subtitle) = if redact {
            let generic = match active.kind {
                ActivityKind::Media => "媒体播放中",
                ActivityKind::Timer => "计时进行中",
                ActivityKind::Call => "通话进行中",
                ActivityKind::Transfer => "任务进行中",
            };
            (generic.to_string(), "隐私保护已隐藏详情".to_string())
        } else {
            (active.title.clone(), active.subtitle.clone())
        };

        let presentation = if self.expanded && !self.flags.locked {
            IslandPresentation::Expanded
        } else {
            IslandPresentation::Collapsed
        };
        let width_lpx = if presentation == IslandPresentation::Expanded {
            ISLAND_EXPANDED_W as u32
        } else {
            ISLAND_COLLAPSED_W as u32
        };

        IslandProjection {
            presentation,
            active_id: Some(active.id.clone()),
            display_title,
            display_subtitle,
            actions: active.actions.iter().take(ISLAND_MAX_ACTIONS).cloned().collect(),
            overflow_count: visible_items.len().saturating_sub(1),
            selection_frozen: self.selection_frozen(),
            anim_duration_ms,
            width_lpx,
            height_lpx: ISLAND_COLLAPSED_H as u32,
        }
    }
}

// ---------------------------------------------------------------------------
// 5. Unified Widget & Island Hub (Lifecycle, Visibility, Generation Churn)
// ---------------------------------------------------------------------------

pub struct WidgetHub {
    pub clock: ClockProvider,
    pub todo: TodoProvider,
    pub music: MusicProvider,
    pub monitor: MonitorProvider,
    pub island: ActivityIslandState,
    pub mounts: BTreeMap<String, ViewMount>,
    pub next_mount_gen: u64,
    pub open_window_slots: BTreeMap<String, (u64, usize)>, // app_id -> (slot, workspace)
    pub pending_launches: BTreeSet<String>,
    pub windowless_sessions: BTreeMap<String, u64>, // app_id -> session_gen
    pub gpu_exclusive_surfaces_allocated: usize,
    pub stale_callbacks_rejected: u64,
    pub last_action_latencies_ms: Vec<f64>,
}

impl WidgetHub {
    pub fn new(todo_store_path: Option<PathBuf>, now_epoch_secs: i64, tz_offset_secs: i32) -> Self {
        let media_root = std::env::var_os("AUTO_MEDIA_ROOT").map(PathBuf::from);
        let music_session = std::env::var_os("AUTO_MUSIC_SESSION_FILE")
            .map(PathBuf::from)
            .or_else(|| {
                todo_store_path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(|dir| dir.join("music-session.json"))
            });
        let mut hub = Self {
            clock: ClockProvider::new(now_epoch_secs, tz_offset_secs),
            todo: TodoProvider::open(todo_store_path),
            music: MusicProvider::from_media_root(media_root.as_deref(), music_session),
            monitor: MonitorProvider::default(),
            island: ActivityIslandState::default(),
            mounts: BTreeMap::new(),
            next_mount_gen: 1,
            open_window_slots: BTreeMap::new(),
            pending_launches: BTreeSet::new(),
            windowless_sessions: BTreeMap::new(),
            gpu_exclusive_surfaces_allocated: 0,
            stale_callbacks_rejected: 0,
            last_action_latencies_ms: Vec::new(),
        };
        for app in ["012-clock", "013-todo", "020-music-player", "025-sys-monitor"] {
            hub.windowless_sessions.insert(app.to_string(), 1);
        }
        hub
    }

    pub fn mount_view(
        &mut self,
        instance_id: &str,
        app_id: &str,
        surface: ViewSurface,
        workspace_id: usize,
        theme_dark: bool,
    ) -> u64 {
        if let Some(prev) = self.mounts.remove(instance_id) {
            if prev.exclusive_surface_allocated {
                self.gpu_exclusive_surfaces_allocated =
                    self.gpu_exclusive_surfaces_allocated.saturating_sub(1);
            }
        }
        let gen = self.next_mount_gen;
        self.next_mount_gen += 1;
        let rev = self.provider_revision(app_id);
        self.gpu_exclusive_surfaces_allocated += 1;
        self.mounts.insert(
            instance_id.to_string(),
            ViewMount {
                instance_id: instance_id.to_string(),
                app_id: app_id.to_string(),
                surface,
                mount_gen: gen,
                workspace_id,
                visible: true,
                occluded: false,
                theme_dark,
                subscribed_ticks: true,
                exclusive_surface_allocated: true,
                last_drawn_rev: rev,
                redraws_while_visible: 1,
                redraws_while_hidden: 0,
                disconnected: false,
                last_updated_epoch_s: now_unix_secs(),
            },
        );
        gen
    }

    pub fn unmount_view(&mut self, instance_id: &str) -> bool {
        let Some(m) = self.mounts.remove(instance_id) else {
            return false;
        };
        if m.exclusive_surface_allocated {
            self.gpu_exclusive_surfaces_allocated =
                self.gpu_exclusive_surfaces_allocated.saturating_sub(1);
        }
        // Authorized background tasks (e.g. playing music) are owned by provider
        // and intentionally continue even after all UI mounts exit.
        true
    }

    pub fn active_subscription_count(&self) -> usize {
        self.mounts.values().filter(|m| m.subscribed_ticks).count()
    }

    pub fn provider_revision(&self, app_id: &str) -> u64 {
        match app_id {
            "012-clock" => self.clock.revision,
            "013-todo" => self.todo.doc.revision,
            "020-music-player" => self.music.revision,
            "025-sys-monitor" => self.monitor.revision,
            _ => 0,
        }
    }

    pub fn mark_disconnected(&mut self, instance_id: &str, disconnected: bool) {
        if let Some(m) = self.mounts.get_mut(instance_id) {
            m.disconnected = disconnected;
            if disconnected {
                m.subscribed_ticks = false;
            } else {
                m.subscribed_ticks = m.visible && !m.occluded;
                m.last_updated_epoch_s = now_unix_secs();
            }
        }
    }

    /// Update mount visibility/occlusion/workspace/theme (V-04 / AC-04).
    /// Halts tick subscriptions while occluded or off-workspace; refreshes to
    /// latest revision immediately on re-show or theme flip.
    pub fn sync_mount_visibility(
        &mut self,
        instance_id: &str,
        active_workspace: usize,
        occluded: bool,
        theme_dark: bool,
    ) -> bool {
        let Some(app_id) = self.mounts.get(instance_id).map(|m| m.app_id.clone()) else {
            return false;
        };
        let rev = self.provider_revision(&app_id);
        let Some(m) = self.mounts.get_mut(instance_id) else {
            return false;
        };
        let was_active = m.visible && !m.occluded;
        let on_ws = m.workspace_id == active_workspace || m.workspace_id == 0;
        m.visible = on_ws;
        m.occluded = occluded;
        let is_active = m.visible && !m.occluded && !m.disconnected;
        m.subscribed_ticks = is_active;

        let theme_flipped = m.theme_dark != theme_dark;
        m.theme_dark = theme_dark;
        if is_active && (!was_active || theme_flipped || m.last_drawn_rev != rev) {
            m.last_drawn_rev = rev;
            m.redraws_while_visible += 1;
            m.last_updated_epoch_s = now_unix_secs();
            return true;
        }
        false
    }

    /// Periodic tick: hidden/occluded mounts perform ZERO redraws, while
    /// authorized background tasks (playing music, running timer) advance.
    pub fn tick(&mut self, now_epoch_secs: i64, advance_music_s: u32, sample_monitor: bool) {
        let _ = self.clock.sync_wall_clock(now_epoch_secs);
        if self.music.playing && advance_music_s > 0 {
            let _ = self.music.advance_seconds(advance_music_s);
        }
        let any_monitor_subscribed = self
            .mounts
            .values()
            .any(|m| m.app_id == "025-sys-monitor" && m.subscribed_ticks);
        if sample_monitor && any_monitor_subscribed {
            let _ = self.monitor.sample_system();
        }
        self.sync_island_from_providers();

        let revs: BTreeMap<&'static str, u64> = [
            ("012-clock", self.clock.revision),
            ("013-todo", self.todo.doc.revision),
            ("020-music-player", self.music.revision),
            ("025-sys-monitor", self.monitor.revision),
        ]
        .into_iter()
        .collect();

        for m in self.mounts.values_mut() {
            if !m.subscribed_ticks || !m.visible || m.occluded || m.disconnected {
                continue;
            }
            if let Some(&rev) = revs.get(m.app_id.as_str()) {
                if m.last_drawn_rev != rev {
                    m.last_drawn_rev = rev;
                    m.redraws_while_visible += 1;
                    m.last_updated_epoch_s = now_unix_secs();
                }
            }
        }
    }

    pub fn sync_island_from_providers(&mut self) {
        let timer_already_in_island = self
            .island
            .items
            .iter()
            .find(|i| i.id == "activity:clock-timer")
            .cloned();
        if self.clock.timer_running
            || (self.clock.timer_active && self.clock.timer_remaining_s > 0)
        {
            // F-03: Preserve user pin state across ticks AND keep paused timer
            // entry alive (§5.3 "暂停保留入口") until explicitly reset or finished.
            let prev_pinned = timer_already_in_island
                .as_ref()
                .map_or(false, |i| i.pinned);
            let mins = self.clock.timer_remaining_s / 60;
            let secs = self.clock.timer_remaining_s % 60;
            self.island.upsert(ActivityItem {
                id: "activity:clock-timer".into(),
                task_identity: TaskActivityIdentity {
                    provider_id: "012-clock".into(),
                    task_id: "timer-1".into(),
                },
                kind: ActivityKind::Timer,
                title: format!("计时器 {mins:02}:{secs:02}"),
                subtitle: if self.clock.timer_running {
                    "时钟倒计时进行中".into()
                } else {
                    "计时器已暂停".into()
                },
                progress_pct: None,
                pinned: prev_pinned,
                paused: !self.clock.timer_running,
                private_title: false,
                authorized_on_lockscreen: true,
                actions: vec![
                    IslandAction {
                        id: "clock:timer_toggle".into(),
                        label: if self.clock.timer_running {
                            "暂停".into()
                        } else {
                            "继续".into()
                        },
                    },
                    IslandAction {
                        id: "clock:timer_reset".into(),
                        label: "重置".into(),
                    },
                ],
                updated_rev: self.clock.revision,
            });
        } else {
            self.island.remove("activity:clock-timer");
        }

        let ms = self.music.snapshot();
        if ms.playing || self.island.items.iter().any(|i| i.id == "activity:music") {
            let mm = ms.position_s / 60;
            let ss = ms.position_s % 60;
            let dm = ms.duration_s / 60;
            let ds = ms.duration_s % 60;
            let pct = if ms.duration_s > 0 {
                ((ms.position_s as u64 * 100) / ms.duration_s as u64).min(100) as u8
            } else {
                0
            };
            self.island.upsert(ActivityItem {
                id: "activity:music".into(),
                task_identity: TaskActivityIdentity {
                    provider_id: "020-music-player".into(),
                    task_id: ms.playback_instance_id.clone(),
                },
                kind: ActivityKind::Media,
                title: ms.title.clone(),
                subtitle: format!("{} · {mm:02}:{ss:02}/{dm:02}:{ds:02}", ms.artist),
                progress_pct: Some(pct),
                pinned: self
                    .island
                    .items
                    .iter()
                    .find(|i| i.id == "activity:music")
                    .map_or(false, |i| i.pinned),
                paused: !ms.playing,
                private_title: true,
                authorized_on_lockscreen: false,
                actions: vec![
                    IslandAction {
                        id: "music:prev_track".into(),
                        label: "⏮".into(),
                    },
                    IslandAction {
                        id: "music:play_pause".into(),
                        label: if ms.playing { "⏸".into() } else { "▶".into() },
                    },
                    IslandAction {
                        id: "music:next_track".into(),
                        label: "⏭".into(),
                    },
                ],
                updated_rev: ms.revision,
            });
        }
    }

    /// Dispatch a named widget/island action with mount-generation check,
    /// request-id idempotency, and latency measurement.
    pub fn dispatch_action(
        &mut self,
        instance_id: Option<&str>,
        mount_gen: u64,
        request_id: &str,
        app_id: &str,
        action: &str,
        arg: Option<&str>,
        expected_rev: Option<u64>,
    ) -> ActionReceipt {
        let t0 = Instant::now();
        if let Some(inst) = instance_id {
            match self.mounts.get(inst) {
                Some(m) if m.mount_gen == mount_gen && !m.disconnected => {}
                _ => {
                    self.stale_callbacks_rejected += 1;
                    return ActionReceipt {
                        request_id: request_id.to_string(),
                        provider_id: app_id.to_string(),
                        status: ReceiptStatus::StaleGeneration,
                        committed_rev: self.provider_revision(app_id),
                        mount_gen,
                    };
                }
            }
        }
        let receipt = match (app_id, action) {
            ("013-todo", "toggle_done") => {
                let item_id = arg.unwrap_or("wi-1");
                self.todo
                    .toggle_done(request_id, item_id, expected_rev, mount_gen)
            }
            ("020-music-player", act) => {
                let r = self
                    .music
                    .apply_action(request_id, act, expected_rev, mount_gen);
                self.sync_island_from_providers();
                r
            }
            ("012-clock", "timer_toggle") => {
                let rev = self.clock.toggle_timer();
                self.sync_island_from_providers();
                ActionReceipt {
                    request_id: request_id.to_string(),
                    provider_id: "012-clock".into(),
                    status: ReceiptStatus::Applied,
                    committed_rev: rev,
                    mount_gen,
                }
            }
            ("012-clock", "timer_reset") => {
                let rev = self.clock.reset_timer(0);
                self.island.remove("activity:clock-timer");
                self.sync_island_from_providers();
                ActionReceipt {
                    request_id: request_id.to_string(),
                    provider_id: "012-clock".into(),
                    status: ReceiptStatus::Applied,
                    committed_rev: rev,
                    mount_gen,
                }
            }
            ("025-sys-monitor", "refresh") => {
                self.monitor.sample_system();
                ActionReceipt {
                    request_id: request_id.to_string(),
                    provider_id: "025-sys-monitor".into(),
                    status: ReceiptStatus::Applied,
                    committed_rev: self.monitor.revision,
                    mount_gen,
                }
            }
            _ => ActionReceipt {
                request_id: request_id.to_string(),
                provider_id: app_id.to_string(),
                status: ReceiptStatus::Rejected(format!("unsupported:{app_id}:{action}")),
                committed_rev: self.provider_revision(app_id),
                mount_gen,
            },
        };
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.last_action_latencies_ms.push(elapsed_ms);
        receipt
    }

    pub fn query_receipt(&self, provider_id: &str, request_id: &str) -> Option<&ActionReceipt> {
        match provider_id {
            "013-todo" => self.todo.receipts.get(request_id),
            "020-music-player" => self.music.receipts.get(request_id),
            _ => None,
        }
    }

    /// §5.2: Existing main window -> focus in its workspace; windowless session
    /// -> in-place promote; pending launch -> coalesce; otherwise launch once.
    pub fn open_or_promote(&mut self, app_id: &str) -> OpenOrPromoteAction {
        if let Some(&(slot, workspace)) = self.open_window_slots.get(app_id) {
            return OpenOrPromoteAction::FocusExistingWindow { slot, workspace };
        }
        if self.pending_launches.contains(app_id) {
            return OpenOrPromoteAction::CoalescedPendingLaunch;
        }
        if let Some(&session_gen) = self.windowless_sessions.get(app_id) {
            self.pending_launches.insert(app_id.to_string());
            return OpenOrPromoteAction::PromoteWindowless { session_gen };
        }
        self.pending_launches.insert(app_id.to_string());
        self.windowless_sessions.insert(app_id.to_string(), 1);
        OpenOrPromoteAction::LaunchNew { session_gen: 1 }
    }

    pub fn on_window_docked(&mut self, app_id: &str, slot: u64, workspace: usize) {
        self.pending_launches.remove(app_id);
        self.open_window_slots
            .insert(app_id.to_string(), (slot, workspace));
    }

    pub fn on_window_closed(&mut self, app_id: &str) {
        self.pending_launches.remove(app_id);
        self.open_window_slots.remove(app_id);
        // Windowless session and authorized background tasks (e.g. music playback)
        // stay alive after closing the main window.
    }

    /// Clear a pending launch if child spawn failed so future open/promote
    /// attempts are never permanently stuck coalesced (F-03).
    pub fn on_launch_failed(&mut self, app_id: &str) {
        self.pending_launches.remove(app_id);
    }

    pub fn copy_active_island_to_grid(&self, free_cells_available: bool) -> CopyToGridResult {
        if self.island.selected_id.is_none() {
            return CopyToGridResult::NoActiveActivity;
        }
        if free_cells_available {
            CopyToGridResult::Copied
        } else {
            CopyToGridResult::GridFullGuideEdit
        }
    }
}

fn write_json_atomic<T: Serialize>(path: &Path, val: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(val).map_err(|e| e.to_string())?;
    fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v01_clock_monitor_todo_music_real_source_updates_and_reject_fake() {
        let tmp = tempfile::tempdir().unwrap();
        let fake_app = tmp.path().join("fake.at");
        fs::write(&fake_app, "widget App { view { text \"hi\" {} } }\n").unwrap();
        let reg: BTreeSet<String> = ["012-clock".into(), "fake-app".into()].into_iter().collect();
        assert_eq!(
            validate_mini_view_source("unreg", &reg, &fake_app, MINI_PROTOCOL_VERSION, true),
            Err(MiniRejectReason::Unregistered)
        );
        assert_eq!(
            validate_mini_view_source("fake-app", &reg, &fake_app, MINI_PROTOCOL_VERSION, true),
            Err(MiniRejectReason::MissingDeclaration)
        );
        assert_eq!(
            validate_mini_view_source("012-clock", &reg, &fake_app, 99, true),
            Err(MiniRejectReason::VersionMismatch {
                expected: MINI_PROTOCOL_VERSION,
                found: 99
            })
        );

        let todo_file = tmp.path().join("todo.json");
        // 2026-12-27 23:59:30 UTC+8 = epoch 1798387170
        let mut hub = WidgetHub::new(Some(todo_file.clone()), 1_798_387_170, 8 * 3600);
        let c1 = hub.clock.snapshot();
        assert_eq!(c1.time_hm, "23:59");
        assert_eq!(c1.date_label, "2026年12月27日");
        // Cross minute + midnight rollover -> 2026-12-28 00:00:30
        assert!(hub.clock.sync_wall_clock(1_798_387_230));
        let c2 = hub.clock.snapshot();
        assert_eq!(c2.time_hm, "00:00");
        assert_eq!(c2.date_label, "2026年12月28日");
        assert!(c2.revision > c1.revision);

        // Monitor real sample + load rise/drop trend
        let m0 = hub.monitor.snapshot();
        assert!(m0.revision >= 1);
        hub.monitor.record_sample(78.5, 62.0, "controlled-load");
        hub.monitor.record_sample(14.0, 58.0, "controlled-idle");
        let m1 = hub.monitor.snapshot();
        assert_eq!(m1.cpu_trend.iter().rev().take(2).copied().collect::<Vec<_>>(), vec![14, 79]);

        // Music play + advance
        let mg = hub.mount_view("desk:music", "020-music-player", ViewSurface::DesktopWidget, 1, true);
        let r = hub.dispatch_action(Some("desk:music"), mg, "req-m1", "020-music-player", "play", None, None);
        assert_eq!(r.status, ReceiptStatus::Applied);
        assert!(hub.music.advance_seconds(12));
        assert_eq!(hub.music.snapshot().position_s, 12);
    }

    #[test]
    fn v02_todo_single_write_idempotency_and_music_three_surface_consistency() {
        let tmp = tempfile::tempdir().unwrap();
        let todo_file = tmp.path().join("todo.json");
        let mut hub = WidgetHub::new(Some(todo_file.clone()), 1_798_387_000, 8 * 3600);
        let mg_todo = hub.mount_view("desk:todo", "013-todo", ViewSurface::DesktopWidget, 1, true);
        let rev0 = hub.todo.doc.revision;
        assert_eq!(hub.todo.incomplete_count(), 3);

        // Windowless toggle once
        let r1 = hub.dispatch_action(
            Some("desk:todo"),
            mg_todo,
            "todo-req-1",
            "013-todo",
            "toggle_done",
            Some("wi-1"),
            Some(rev0),
        );
        assert_eq!(r1.status, ReceiptStatus::Applied);
        assert_eq!(hub.todo.doc.write_count, 1);

        // Duplicate request_id -> no second write!
        let r_dup = hub.dispatch_action(
            Some("desk:todo"),
            mg_todo,
            "todo-req-1",
            "013-todo",
            "toggle_done",
            Some("wi-1"),
            Some(rev0),
        );
        assert_eq!(r_dup.status, ReceiptStatus::DuplicateNoOp);
        assert_eq!(hub.todo.doc.write_count, 1);

        // Stale revision -> rejected, zero extra writes!
        let r_stale = hub.dispatch_action(
            Some("desk:todo"),
            mg_todo,
            "todo-req-stale",
            "013-todo",
            "toggle_done",
            Some("wi-2"),
            Some(rev0),
        );
        assert_eq!(r_stale.status, ReceiptStatus::StaleRevision);
        assert_eq!(hub.todo.doc.write_count, 1);

        // Readonly git: item -> rejected, zero extra writes!
        let r_ro = hub.dispatch_action(
            Some("desk:todo"),
            mg_todo,
            "todo-req-ro",
            "013-todo",
            "toggle_done",
            Some("git:ro-1"),
            Some(hub.todo.doc.revision),
        );
        assert!(matches!(r_ro.status, ReceiptStatus::Rejected(_)));
        assert_eq!(hub.todo.doc.write_count, 1);

        // Reopen from disk -> exact same committed state!
        let reopened = TodoProvider::open(Some(todo_file));
        assert_eq!(reopened.doc.revision, hub.todo.doc.revision);
        assert!(reopened.doc.items[0].done);

        // Music across desktop widget, island, main window: single playback instance
        let mg_desk = hub.mount_view("desk:music", "020-music-player", ViewSurface::DesktopWidget, 1, true);
        let mg_isl = hub.mount_view("island:music", "020-music-player", ViewSurface::ActivityIsland, 0, true);
        hub.dispatch_action(Some("desk:music"), mg_desk, "m-play", "020-music-player", "play", None, None);
        hub.music.advance_seconds(25);
        // Pause from island
        hub.dispatch_action(Some("island:music"), mg_isl, "m-pause", "020-music-player", "pause", None, None);
        assert!(!hub.music.snapshot().playing);
        // Promote windowless -> resume -> close window -> re-promote: same track/second/instance
        assert!(matches!(hub.open_or_promote("020-music-player"), OpenOrPromoteAction::PromoteWindowless { .. }));
        hub.on_window_docked("020-music-player", 7, 1);
        let mg_win = hub.mount_view("win:music", "020-music-player", ViewSurface::MainWindow, 1, true);
        hub.dispatch_action(Some("win:music"), mg_win, "m-resume", "020-music-player", "play", None, None);
        hub.music.advance_seconds(10);
        hub.on_window_closed("020-music-player");
        hub.unmount_view("win:music");
        // Closing window keeps authorized background playback alive!
        let snap = hub.music.snapshot();
        assert!(snap.playing);
        assert_eq!(snap.position_s, 35);
        assert_eq!(snap.playback_instance_count, 1);
    }

    #[test]
    fn v03_island_arbitration_freeze_privacy_focus_and_copy_to_grid() {
        let mut hub = WidgetHub::new(None, 1_798_387_000, 0);
        // Media + Transfer + Timer contention
        hub.music.playing = true;
        hub.sync_island_from_providers();
        hub.island.upsert(ActivityItem {
            id: "activity:dl-1".into(),
            task_identity: TaskActivityIdentity {
                provider_id: "acs-download".into(),
                task_id: "dl-42".into(),
            },
            kind: ActivityKind::Transfer,
            title: "secret-report.pdf".into(),
            subtitle: "45%".into(),
            progress_pct: Some(45),
            pinned: false,
            paused: false,
            private_title: true,
            authorized_on_lockscreen: false,
            actions: vec![IslandAction { id: "dl:pause".into(), label: "暂停".into() }],
            updated_rev: 2,
        });
        assert_eq!(hub.island.project().active_id.as_deref(), Some("activity:music"));
        assert_eq!(hub.island.project().overflow_count, 1);

        // Expand while holding focus slot 9 -> incoming higher-priority timer MUST NOT steal buttons!
        hub.island.set_expanded(true, Some(9));
        hub.clock.toggle_timer();
        hub.sync_island_from_providers();
        let proj_frozen = hub.island.project();
        assert!(proj_frozen.selection_frozen);
        assert_eq!(proj_frozen.active_id.as_deref(), Some("activity:music"));
        assert_eq!(proj_frozen.overflow_count, 2);

        // Dismiss collapses and restores focus slot 9, then higher-priority Timer takes over
        assert_eq!(hub.island.dismiss(), Some(9));
        assert_eq!(hub.island.project().active_id.as_deref(), Some("activity:clock-timer"));

        // Screen sharing redacts private media title; lockscreen hides unauthorized media
        hub.island.pin("activity:music", true);
        hub.island.flags.screen_sharing = true;
        assert!(!hub.island.project().display_title.contains("Tea House"));
        hub.island.flags.screen_sharing = false;
        hub.island.flags.locked = true;
        assert!(!hub.island.project().display_title.contains("Tea House"));
        hub.island.flags.locked = false;

        // Fullscreen folds to tray
        hub.island.flags.fullscreen = true;
        assert_eq!(hub.island.project().presentation, IslandPresentation::TrayFolded);
        hub.island.flags.fullscreen = false;

        // Reduced motion <= 80ms, normal 140..200ms
        assert!((140..=200).contains(&hub.island.project().anim_duration_ms));
        hub.island.flags.reduced_motion = true;
        assert!(hub.island.project().anim_duration_ms <= 80);

        // Copy to grid full-grid guidance
        assert_eq!(hub.copy_active_island_to_grid(true), CopyToGridResult::Copied);
        assert_eq!(hub.copy_active_island_to_grid(false), CopyToGridResult::GridFullGuideEdit);
    }

    #[test]
    fn v04_occlusion_workspace_theme_flip_and_ten_round_generation_churn() {
        let mut hub = WidgetHub::new(None, 1_798_387_000, 0);
        let g1 = hub.mount_view("desk:mon", "025-sys-monitor", ViewSurface::DesktopWidget, 1, true);
        let g_music = hub.mount_view("desk:music", "020-music-player", ViewSurface::DesktopWidget, 1, true);
        hub.dispatch_action(Some("desk:music"), g_music, "m1", "020-music-player", "play", None, None);

        // Fully occluded for 60 ticks (60s) -> 0 redraws while hidden, music continues!
        hub.sync_mount_visibility("desk:mon", 1, true, true);
        hub.sync_mount_visibility("desk:music", 1, true, true);
        let mon_draws_before = hub.mounts["desk:mon"].redraws_while_visible;
        for s in 1..=60 {
            hub.tick(1_798_387_000 + s, 1, true);
        }
        assert_eq!(hub.mounts["desk:mon"].redraws_while_visible, mon_draws_before);
        assert_eq!(hub.mounts["desk:mon"].redraws_while_hidden, 0);
        assert_eq!(hub.music.snapshot().position_s, 60);

        // Switch away to workspace 2 for 60s + theme flip -> re-show gets fresh rev immediately!
        hub.sync_mount_visibility("desk:mon", 2, false, false);
        for s in 61..=120 {
            hub.tick(1_798_387_000 + s, 1, true);
        }
        assert!(!hub.mounts["desk:mon"].subscribed_ticks);
        assert!(hub.sync_mount_visibility("desk:music", 1, false, false));
        assert_eq!(hub.mounts["desk:music"].last_drawn_rev, hub.music.revision);

        // 10 rounds of mount/disconnect/reconnect/unmount + stale callback injection
        let mut prev_gen = g1;
        for round in 0..10 {
            hub.mark_disconnected("desk:mon", true);
            let stale = hub.dispatch_action(
                Some("desk:mon"),
                prev_gen,
                &format!("stale-{round}"),
                "025-sys-monitor",
                "refresh",
                None,
                None,
            );
            assert_eq!(stale.status, ReceiptStatus::StaleGeneration);
            hub.unmount_view("desk:mon");
            let next_gen = hub.mount_view("desk:mon", "025-sys-monitor", ViewSurface::DesktopWidget, 1, false);
            // Inject old generation callback after remount -> rejected!
            let old_cb = hub.dispatch_action(
                Some("desk:mon"),
                prev_gen,
                &format!("old-cb-{round}"),
                "025-sys-monitor",
                "refresh",
                None,
                None,
            );
            assert_eq!(old_cb.status, ReceiptStatus::StaleGeneration);
            prev_gen = next_gen;
        }
        hub.unmount_view("desk:mon");
        hub.unmount_view("desk:music");
        assert_eq!(hub.gpu_exclusive_surfaces_allocated, 0);
        assert_eq!(hub.active_subscription_count(), 0);
        assert!(hub.stale_callbacks_rejected >= 20);
    }

    #[test]
    fn r2_compiler_mini_parser_fp_http_music_media_root_and_timer_pin() {
        // 1. Compiler parser rejects commented `// view mini { ... }` and accepts real AST
        let commented = "widget App {\n    // view mini { text \"fake\" }\n    view { text \"main\" }\n}\n";
        assert!(parse_compiled_mini_view(Path::new("fake.at"), commented).is_none());
        let valid = "widget App {\n    msg { PlayPause, NextTrack }\n    view { text \"main\" }\n    view mini { text \"mini\" }\n}\n";
        let msgs = parse_compiled_mini_view(Path::new("ok.at"), valid).expect("valid AST");
        assert!(msgs.contains(&"PlayPause".to_string()));
        assert!(msgs.contains(&"NextTrack".to_string()));

        // 2. Timer pin persists across sync_island_from_providers() and paused timer stays alive
        let mut hub = WidgetHub::new(None, 1_798_387_000, local_tz_offset_secs());
        hub.clock.toggle_timer(); // start
        hub.sync_island_from_providers();
        hub.island.pin("activity:clock-timer", true);
        hub.tick(1_798_387_001, 1, true);
        assert!(
            hub.island
                .items
                .iter()
                .find(|e| e.id == "activity:clock-timer")
                .is_some_and(|e| e.pinned),
            "pinned flag must survive periodic sync ticks"
        );
        hub.clock.toggle_timer(); // pause
        hub.sync_island_from_providers();
        assert!(
            hub.island
                .items
                .iter()
                .find(|e| e.id == "activity:clock-timer")
                .is_some_and(|e| e.paused && e.pinned),
            "paused timer must remain in Activity Island until reset or finished"
        );
        hub.clock.reset_timer(300);
        hub.sync_island_from_providers();
        assert!(!hub.island.items.iter().any(|e| e.id == "activity:clock-timer"));

        // 3. MusicProvider scans real AUTO_MEDIA_ROOT WAV files and persists shared session
        let tmp_dir = std::env::temp_dir().join(format!("ux03-r2-media-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let wav_path = tmp_dir.join("01_test_tone.wav");
        // Minimal valid 1-second 8kHz 8-bit mono RIFF/WAVE header (8000 bytes data -> 1s)
        let mut wav = Vec::with_capacity(44 + 8000);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36u32 + 8000).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&8000u32.to_le_bytes()); // sample rate
        wav.extend_from_slice(&8000u32.to_le_bytes()); // byte rate
        wav.extend_from_slice(&1u16.to_le_bytes()); // block align
        wav.extend_from_slice(&8u16.to_le_bytes()); // bits per sample
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&8000u32.to_le_bytes());
        wav.resize(44 + 8000, 128);
        fs::write(&wav_path, &wav).unwrap();
        let session_path = tmp_dir.join("music-session.json");
        let mut mp = MusicProvider::from_media_root(Some(&tmp_dir), Some(session_path.clone()));
        assert_eq!(mp.queue.len(), 1);
        assert_eq!(mp.queue[0].title, "01_test_tone");
        assert_eq!(mp.queue[0].duration_s, 1);
        mp.apply_action("m-play", "play", None, 1);
        let mp_reloaded = MusicProvider::from_media_root(Some(&tmp_dir), Some(session_path));
        assert!(mp_reloaded.playing);
        assert_eq!(mp_reloaded.revision, mp.revision);
        let _ = fs::remove_dir_all(&tmp_dir);

        // 4. TodoProvider real HTTP work-items.fpack/1 round-trip via loopback TcpListener
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            use std::io::{Read, Write};
            for step in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let body = if step == 0 {
                    r#"{"ok":true,"current_rev":3,"items":[{"id":7,"title":"FP Todo","status":"todo","source_ref":"desktop:widget","rev":3}]}"#
                } else {
                    r#"{"ok":true,"replayed":false,"current_rev":4,"item":{"id":7,"status":"done","rev":4}}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        let mut todo = TodoProvider::open_with_fp(None, Some(format!("http://{addr}")));
        assert_eq!(todo.doc.items.len(), 1);
        assert_eq!(todo.doc.items[0].id, "7");
        assert_eq!(todo.doc.revision, 3);
        let rc = todo.toggle_done("op-fp-1", "7", Some(3), 1);
        assert_eq!(rc.status, ReceiptStatus::Applied);
        assert_eq!(rc.committed_rev, 4);
        assert!(todo.doc.items[0].done);
        server.join().unwrap();
    }
}

fn scan_media_root_tracks(root: &Path) -> Vec<MusicTrack> {
    let mut files = Vec::new();
    let Ok(rd) = fs::read_dir(root) else {
        return Vec::new();
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(ext.as_str(), "wav" | "mp3" | "flac" | "ogg" | "m4a") {
            files.push(path);
        }
    }
    files.sort();
    files
        .into_iter()
        .enumerate()
        .map(|(idx, path)| {
            let title = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Local Track")
                .to_string();
            let duration_s = parse_wav_duration_secs(&path).unwrap_or(180);
            MusicTrack {
                id: format!("local-{}", idx + 1),
                title,
                artist: "本地曲库".into(),
                duration_s,
            }
        })
        .collect()
}

fn parse_wav_duration_secs(path: &Path) -> Option<u32> {
    let bytes = fs::read(path).ok()?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let byte_rate = u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]);
    if byte_rate == 0 {
        return None;
    }
    // Locate `data` chunk
    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_len = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]);
        if chunk_id == b"data" {
            return Some((chunk_len / byte_rate).max(1));
        }
        pos = pos.saturating_add(8).saturating_add(chunk_len as usize);
    }
    None
}

fn fp_http_post_json(
    base_url: &str,
    path: &str,
    payload: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;

    let host_port = base_url
        .strip_prefix("http://")
        .or_else(|| base_url.strip_prefix("https://"))
        .unwrap_or(base_url)
        .split('/')
        .next()
        .unwrap_or("127.0.0.1:17815");
    let mut stream = TcpStream::connect(host_port).map_err(|e| format!("fp connect: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
    let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("fp write: {e}"))?;
    let mut raw = String::new();
    stream
        .read_to_string(&mut raw)
        .map_err(|e| format!("fp read: {e}"))?;
    let json_body = raw
        .split_once("\r\n\r\n")
        .map(|(_, b)| b)
        .or_else(|| raw.split_once("\n\n").map(|(_, b)| b))
        .unwrap_or(&raw);
    serde_json::from_str(json_body).map_err(|e| format!("fp json: {e}"))
}
