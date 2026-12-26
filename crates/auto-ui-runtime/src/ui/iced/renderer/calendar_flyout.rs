//! AutoOS 桌面任务栏日历与行程弹窗（Windows 11 / macOS / GNOME 风格）。
//!
//! 点击任务栏右下角时间与日期区域切换显示，锚定在任务栏上方右侧：
//! - 实时数字时钟（`HH:MM:SS`）与完整中文日期（`YYYY年M月D日 星期X`）；
//! - 可交互迷你月历（上/下月、回今天、周一/周日起始切换、事件密度圆点）；
//! - 选中日期行程列表（直读 `auto-calendar` v2 本地存储并展开重复日程）；
//! - 内联快速新建日程（优先投递运行中的 `auto-calendar` 后端，离线时按
//!   CALENDAR-002 v2 协议安全落盘，遇 `recovery_unproven` 严格 fail-closed 拒写）；
//! - 一键「打开日历」拉起或聚焦完整版 `016-calendar` 应用窗口。

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Weekday};
use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, Size, Vector};
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::ui::desktop_protocol::message::WRect;

pub(super) const FLYOUT_W: f32 = 364.0;
pub(super) const FLYOUT_RIGHT_MARGIN: f32 = 12.0;
pub(super) const FLYOUT_BOTTOM_GAP: f32 = 10.0;
const MAX_RECURRENCE_STEPS: usize = 4000;

#[derive(Debug, Clone)]
pub(super) enum CalendarFlyoutMsg {
    Close,
    PrevMonth,
    NextMonth,
    GoToday,
    SelectDate(String),
    ToggleWeekStart,
    QuickTitleChanged(String),
    QuickCreate,
    OpenFullApp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FlyoutEvent {
    pub id: String,
    pub title: String,
    pub start: String,
    pub end: String,
    pub all_day: bool,
    pub category: String,
    pub location: String,
    pub recurrence: String,
    pub is_occurrence: bool,
    pub reminder_min: i64,
    pub status: String,
}

#[derive(Debug, Clone)]
struct StoredEvent {
    id: String,
    title: String,
    start: String,
    end: String,
    notes: String,
    all_day: bool,
    category: String,
    location: String,
    recurrence: String,
    recurrence_until: String,
    exdates: String,
    reminder_min: i64,
    status: String,
}

#[derive(Debug, Clone)]
struct MiniCell {
    date_str: String,
    day_num: u32,
    lunar_label: String,
    lunar_highlight: bool,
    holiday_kind: &'static str,
    is_other_month: bool,
    is_today: bool,
    is_selected: bool,
    event_count: usize,
}

#[derive(Debug, Clone)]
pub(super) struct CalendarFlyoutState {
    pub visible: bool,
    pub view_year: i32,
    pub view_month: u32,
    pub selected_date: String,
    pub today: String,
    pub week_start_sun: bool,
    pub show_lunar: bool,
    pub show_holidays_cn: bool,
    pub quick_title: String,
    pub status_err: String,
    pub status_ok: String,
    pub recovery_unproven: bool,
    pub due_reminder: Option<String>,
    pub events_by_date: BTreeMap<String, Vec<FlyoutEvent>>,
    last_manifest_mtime: Option<SystemTime>,
    last_refresh_sec: i64,
    data_root_override: Option<PathBuf>,
}

impl Default for CalendarFlyoutState {
    fn default() -> Self {
        let now = Local::now();
        let today = now.format("%Y-%m-%d").to_string();
        Self {
            visible: false,
            view_year: now.year(),
            view_month: now.month(),
            selected_date: today.clone(),
            today,
            week_start_sun: false,
            show_lunar: true,
            show_holidays_cn: true,
            quick_title: String::new(),
            status_err: String::new(),
            status_ok: String::new(),
            recovery_unproven: false,
            due_reminder: None,
            events_by_date: BTreeMap::new(),
            last_manifest_mtime: None,
            last_refresh_sec: 0,
            data_root_override: None,
        }
    }
}

/// Format taskbar bottom-right date line (`M月D日 周X`), matching shell.at contract.
pub(super) fn format_taskbar_date(now: &chrono::DateTime<Local>) -> String {
    format!(
        "{}月{}日 {}",
        now.month(),
        now.day(),
        cn_weekday_short(now.weekday())
    )
}

pub(super) fn format_full_cn_date(now: &chrono::DateTime<Local>) -> String {
    format!(
        "{}年{}月{}日 {}",
        now.year(),
        now.month(),
        now.day(),
        cn_weekday_long(now.weekday())
    )
}

fn cn_weekday_short(wd: Weekday) -> &'static str {
    match wd {
        Weekday::Mon => "周一",
        Weekday::Tue => "周二",
        Weekday::Wed => "周三",
        Weekday::Thu => "周四",
        Weekday::Fri => "周五",
        Weekday::Sat => "周六",
        Weekday::Sun => "周日",
    }
}

fn cn_weekday_long(wd: Weekday) -> &'static str {
    match wd {
        Weekday::Mon => "星期一",
        Weekday::Tue => "星期二",
        Weekday::Wed => "星期三",
        Weekday::Thu => "星期四",
        Weekday::Fri => "星期五",
        Weekday::Sat => "星期六",
        Weekday::Sun => "星期日",
    }
}

/// Resolve `auto-calendar`'s isolated data root in the exact order frozen in
/// `apps/auto-calendar/src/back/repository.at`.
pub(super) fn resolve_calendar_data_root() -> PathBuf {
    if let Ok(over) = std::env::var("AUTO_CALENDAR_DATA") {
        let t = over.trim();
        if !t.is_empty() {
            return PathBuf::from(t);
        }
    }
    if let Ok(base) = std::env::var("APPDATA") {
        let t = base.trim();
        if !t.is_empty() {
            return PathBuf::from(t).join("auto-calendar");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        let t = xdg.trim();
        if !t.is_empty() {
            return PathBuf::from(t).join("auto-calendar");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let t = home.trim();
        if !t.is_empty() {
            return PathBuf::from(t)
                .join(".local")
                .join("share")
                .join("auto-calendar");
        }
    }
    PathBuf::from("./auto-calendar-data")
}

/// Viewport rectangle occupied by the calendar flyout card (bottom-right above taskbar).
pub(super) fn flyout_rect(viewport: Size, band_h: f32) -> WRect {
    let w = FLYOUT_W.min((viewport.width - 24.0).max(260.0));
    let avail_h = (viewport.height - band_h - FLYOUT_BOTTOM_GAP - 16.0).max(280.0);
    let h = avail_h.min(604.0);
    let x = (viewport.width - w - FLYOUT_RIGHT_MARGIN).max(8.0);
    let y = (viewport.height - band_h - FLYOUT_BOTTOM_GAP - h).max(8.0);
    WRect::new(x, y, w, h)
}

impl CalendarFlyoutState {
    #[cfg(test)]
    fn with_data_root(root: PathBuf, today: NaiveDate) -> Self {
        let today_str = today.format("%Y-%m-%d").to_string();
        Self {
            visible: false,
            view_year: today.year(),
            view_month: today.month(),
            selected_date: today_str.clone(),
            today: today_str,
            week_start_sun: false,
            show_lunar: true,
            show_holidays_cn: true,
            quick_title: String::new(),
            status_err: String::new(),
            status_ok: String::new(),
            recovery_unproven: false,
            due_reminder: None,
            events_by_date: BTreeMap::new(),
            last_manifest_mtime: None,
            last_refresh_sec: 0,
            data_root_override: Some(root),
        }
    }

    fn data_root(&self) -> PathBuf {
        self.data_root_override
            .clone()
            .unwrap_or_else(resolve_calendar_data_root)
    }

    pub(super) fn toggle(&mut self) {
        self.visible = !self.visible;
        if self.visible {
            let now = Local::now();
            self.today = now.format("%Y-%m-%d").to_string();
            if self.selected_date.is_empty() {
                self.selected_date = self.today.clone();
            }
            self.status_ok.clear();
            self.refresh_from_store(true);
        }
    }

    pub(super) fn close(&mut self) {
        self.visible = false;
    }

    /// Throttled live sync while flyout is open so edits made inside the full
    /// `auto-calendar` app window appear automatically.
    pub(super) fn poll_live_refresh(&mut self) {
        if !self.visible {
            return;
        }
        let now = Local::now();
        let sec = now.timestamp();
        let today = now.format("%Y-%m-%d").to_string();
        let date_rolled = today != self.today;
        if date_rolled {
            self.today = today;
        }
        if !date_rolled && sec == self.last_refresh_sec {
            return;
        }
        self.last_refresh_sec = sec;
        let manifest_path = self.data_root().join("store").join("manifest.json");
        let cur_mtime = std::fs::metadata(&manifest_path)
            .ok()
            .and_then(|m| m.modified().ok());
        if date_rolled || cur_mtime != self.last_manifest_mtime {
            self.refresh_from_store(false);
        }
    }

    /// Apply a flyout UI message. Returns `true` when the caller should launch
    /// or focus the full `016-calendar` application window.
    pub(super) fn apply(&mut self, msg: CalendarFlyoutMsg) -> bool {
        match msg {
            CalendarFlyoutMsg::Close => {
                self.visible = false;
                false
            }
            CalendarFlyoutMsg::PrevMonth => {
                if self.view_month <= 1 {
                    self.view_year -= 1;
                    self.view_month = 12;
                } else {
                    self.view_month -= 1;
                }
                self.status_ok.clear();
                self.refresh_from_store(false);
                false
            }
            CalendarFlyoutMsg::NextMonth => {
                if self.view_month >= 12 {
                    self.view_year += 1;
                    self.view_month = 1;
                } else {
                    self.view_month += 1;
                }
                self.status_ok.clear();
                self.refresh_from_store(false);
                false
            }
            CalendarFlyoutMsg::GoToday => {
                let now = Local::now();
                self.today = now.format("%Y-%m-%d").to_string();
                self.view_year = now.year();
                self.view_month = now.month();
                self.selected_date = self.today.clone();
                self.status_ok.clear();
                self.refresh_from_store(false);
                false
            }
            CalendarFlyoutMsg::SelectDate(date) => {
                if let Ok(nd) = NaiveDate::parse_from_str(&date, "%Y-%m-%d") {
                    let month_changed = nd.year() != self.view_year || nd.month() != self.view_month;
                    self.selected_date = date;
                    if month_changed {
                        self.view_year = nd.year();
                        self.view_month = nd.month();
                        self.refresh_from_store(false);
                    }
                }
                self.status_ok.clear();
                false
            }
            CalendarFlyoutMsg::ToggleWeekStart => {
                self.week_start_sun = !self.week_start_sun;
                self.refresh_from_store(false);
                false
            }
            CalendarFlyoutMsg::QuickTitleChanged(v) => {
                self.quick_title = v;
                self.status_err.clear();
                self.status_ok.clear();
                false
            }
            CalendarFlyoutMsg::QuickCreate => {
                self.handle_quick_create();
                false
            }
            CalendarFlyoutMsg::OpenFullApp => {
                self.visible = false;
                true
            }
        }
    }

    pub(super) fn refresh_from_store(&mut self, load_prefs: bool) {
        let root = self.data_root();
        let store_dir = root.join("store");
        if load_prefs {
            if let Ok(raw) = std::fs::read_to_string(store_dir.join("preferences.json")) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(ws) = v.get("week_start").and_then(|s| s.as_str()) {
                        self.week_start_sun = ws == "sun";
                    }
                    if let Some(sl) = v.get("show_lunar").and_then(|b| b.as_bool()) {
                        self.show_lunar = sl;
                    }
                    if let Some(sh) = v.get("show_holidays_cn").and_then(|b| b.as_bool()) {
                        self.show_holidays_cn = sh;
                    }
                }
            }
        }

        let manifest_path = store_dir.join("manifest.json");
        self.last_manifest_mtime = std::fs::metadata(&manifest_path)
            .ok()
            .and_then(|m| m.modified().ok());

        let (stored, unproven) = read_calendar_store(&store_dir);
        self.recovery_unproven = unproven;
        if unproven {
            self.status_err = "日历存储处于未验证恢复态（只读预览），请在完整日历中确认。".to_string();
        } else if self.status_err.contains("未验证恢复态") {
            self.status_err.clear();
        }

        let (win_from, win_to) = visible_grid_bounds(self.view_year, self.view_month, self.week_start_sun);
        self.events_by_date = expand_events_for_window(&stored, win_from, win_to);
        let dismissed = read_dismissed_reminders(&store_dir);
        let now_naive = Local::now().naive_local();
        self.due_reminder = compute_top_due_reminder(&stored, &dismissed, now_naive, 60);
    }

    fn handle_quick_create(&mut self) {
        let title = self.quick_title.trim().to_string();
        if title.is_empty() {
            self.status_err = "请输入日程标题".to_string();
            return;
        }
        let date = if self.selected_date.len() == 10 {
            self.selected_date.clone()
        } else {
            self.today.clone()
        };
        let start = format!("{date} 09:00");
        let end = format!("{date} 10:00");

        // 1. Prefer live auto-calendar backend when listening on loopback.
        if let Some(res) = try_http_quick_create(&title, &start, &end) {
            match res {
                Ok(()) => {
                    self.quick_title.clear();
                    self.status_err.clear();
                    self.status_ok = format!("已添加到 {date}");
                    self.refresh_from_store(false);
                    return;
                }
                Err(err) => {
                    self.status_err = err;
                    return;
                }
            }
        }

        // 2. Offline fallback: commit directly to v2 store (fail-closed if unproven).
        let store_dir = self.data_root().join("store");
        match commit_v2_quick_event(&store_dir, &title, &start, &end) {
            Ok(()) => {
                self.quick_title.clear();
                self.status_err.clear();
                self.status_ok = format!("已添加到 {date}");
                self.refresh_from_store(false);
            }
            Err(err) => {
                self.status_err = err;
            }
        }
    }

    fn build_cells(&self) -> Vec<MiniCell> {
        let (start_date, _) =
            visible_grid_bounds(self.view_year, self.view_month, self.week_start_sun);
        let mut cells = Vec::with_capacity(42);
        for i in 0..42i64 {
            let Some(d) = start_date.checked_add_signed(chrono::Duration::days(i)) else {
                continue;
            };
            let ds = d.format("%Y-%m-%d").to_string();
            let count = self.events_by_date.get(&ds).map_or(0, Vec::len);
            let (lunar_label, lunar_highlight) = if self.show_lunar {
                lunar_short_label(d)
            } else {
                (String::new(), false)
            };
            let holiday_kind = if self.show_holidays_cn {
                cn_holiday_kind(d)
            } else {
                ""
            };
            cells.push(MiniCell {
                is_other_month: d.year() != self.view_year || d.month() != self.view_month,
                is_today: ds == self.today,
                is_selected: ds == self.selected_date,
                day_num: d.day(),
                lunar_label,
                lunar_highlight,
                holiday_kind,
                date_str: ds,
                event_count: count,
            });
        }
        cells
    }
}

fn visible_grid_bounds(year: i32, month: u32, week_start_sun: bool) -> (NaiveDate, NaiveDate) {
    let first = NaiveDate::from_ymd_opt(year, month.clamp(1, 12), 1)
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
    let lead = if week_start_sun {
        first.weekday().num_days_from_sunday() as i64
    } else {
        first.weekday().num_days_from_monday() as i64
    };
    let start = first - chrono::Duration::days(lead);
    let end = start + chrono::Duration::days(41);
    (start, end)
}

/// Read events from `store/` without mutating disk. Returns `(events, recovery_unproven)`.
fn read_calendar_store(store_dir: &Path) -> (Vec<StoredEvent>, bool) {
    if !store_dir.exists() {
        return (Vec::new(), false);
    }
    let identity_path = store_dir.join("identity.json");
    let manifest_path = store_dir.join("manifest.json");
    let events_dir = store_dir.join("events");

    let mut unproven = false;
    if identity_path.is_file() {
        match std::fs::read_to_string(&identity_path)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        {
            Some(v) if v.get("schema_version").and_then(|x| x.as_i64()) == Some(2) => {}
            _ => unproven = true,
        }
    }

    if let Ok(raw) = std::fs::read_to_string(&manifest_path) {
        if let Ok(man) = serde_json::from_str::<serde_json::Value>(&raw) {
            // Fast path (CALENDAR-008): read manifest-rev-synced index-v1.json in one I/O when fresh.
            let man_rev = man.get("rev").and_then(|x| x.as_i64()).unwrap_or(-1);
            if !unproven && man_rev >= 0 {
                if let Ok(idx_raw) = std::fs::read_to_string(store_dir.join("index-v1.json")) {
                    if let Ok(idx) = serde_json::from_str::<serde_json::Value>(&idx_raw) {
                        if idx.get("schema_version").and_then(|x| x.as_i64()) == Some(1)
                            && idx.get("rev").and_then(|x| x.as_i64()) == Some(man_rev)
                        {
                            if let Some(items) = idx.get("items").and_then(|v| v.as_array()) {
                                let mut out = Vec::with_capacity(items.len());
                                for v in items {
                                    if let Some(ev) = parse_event_value(v) {
                                        out.push(ev);
                                    }
                                }
                                return (out, false);
                            }
                        }
                    }
                }
            }
            if let Some(arr) = man.get("events").and_then(|v| v.as_array()) {
                let mut out = Vec::with_capacity(arr.len());
                for item in arr {
                    let Some(file) = item.get("file").and_then(|f| f.as_str()) else {
                        continue;
                    };
                    if let Some(ev) = parse_event_file(&events_dir.join(file)) {
                        out.push(ev);
                    }
                }
                return (out, unproven);
            }
        }
    }

    // Missing or unreadable manifest: scan event files read-only and mark unproven if any exist.
    let mut latest_by_id: BTreeMap<String, (String, StoredEvent)> = BTreeMap::new();
    if let Ok(rd) = std::fs::read_dir(&events_dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let fname = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string();
            if let Some(ev) = parse_event_file(&p) {
                let replace = match latest_by_id.get(&ev.id) {
                    Some((prev_name, _)) => fname > *prev_name,
                    None => true,
                };
                if replace {
                    latest_by_id.insert(ev.id.clone(), (fname, ev));
                }
            }
        }
    }
    if !latest_by_id.is_empty() {
        unproven = true;
    }
    (latest_by_id.into_values().map(|(_, ev)| ev).collect(), unproven)
}

fn parse_event_file(path: &Path) -> Option<StoredEvent> {
    let raw = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
    parse_event_value(&v)
}

fn parse_event_value(v: &serde_json::Value) -> Option<StoredEvent> {
    let id = v.get("id")?.as_str()?.to_string();
    let title = v.get("title")?.as_str()?.to_string();
    let start = v.get("start")?.as_str()?.to_string();
    let end = v.get("end")?.as_str()?.to_string();
    Some(StoredEvent {
        id,
        title,
        start,
        end,
        notes: v
            .get("notes")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        all_day: v.get("all_day").and_then(|x| x.as_bool()).unwrap_or(false),
        category: v
            .get("category")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("work")
            .to_string(),
        location: v
            .get("location")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        recurrence: v
            .get("recurrence")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        recurrence_until: v
            .get("recurrence_until")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        exdates: v
            .get("exdates")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        reminder_min: v
            .get("reminder_min")
            .and_then(|x| x.as_i64())
            .unwrap_or(-1),
        status: v
            .get("status")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("planned")
            .to_string(),
    })
}

fn parse_exdates_set(raw: &str) -> HashSet<NaiveDate> {
    let mut set = HashSet::new();
    for tok in raw.split(',') {
        let t = tok.trim();
        if t.len() == 10 {
            if let Ok(d) = NaiveDate::parse_from_str(t, "%Y-%m-%d") {
                set.insert(d);
            }
        }
    }
    set
}

fn read_dismissed_reminders(store_dir: &Path) -> HashSet<String> {
    let mut out = HashSet::new();
    let p = store_dir.join("reminders-dismissed.json");
    if let Ok(raw) = std::fs::read_to_string(&p) {
        if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str::<serde_json::Value>(&raw) {
            for item in arr {
                if let Some(s) = item.as_str() {
                    out.insert(s.to_string());
                }
            }
        }
    }
    out
}

fn parse_wall_dt(s: &str) -> Option<NaiveDateTime> {
    let (d, t_str) = split_dt(s)?;
    let t = NaiveTime::parse_from_str(t_str, "%H:%M").ok()?;
    Some(NaiveDateTime::new(d, t))
}

fn compute_top_due_reminder(
    stored: &[StoredEvent],
    dismissed: &HashSet<String>,
    now_naive: NaiveDateTime,
    window_min: i64,
) -> Option<String> {
    let today = now_naive.date();
    let win_from = today - chrono::Duration::days(1);
    let win_to = today + chrono::Duration::days(2);
    let expanded = expand_events_for_window(stored, win_from, win_to);
    let mut seen_keys = HashSet::new();
    let mut best: Option<(i64, String)> = None;
    for list in expanded.values() {
        for ev in list {
            if ev.reminder_min < 0 || ev.status == "done" || ev.status == "canceled" {
                continue;
            }
            let key = format!("{}@{}", ev.id, ev.start);
            if !seen_keys.insert(key.clone()) || dismissed.contains(&key) {
                continue;
            }
            let (Some(st_dt), Some(en_dt)) = (parse_wall_dt(&ev.start), parse_wall_dt(&ev.end)) else {
                continue;
            };
            if now_naive > en_dt {
                continue;
            }
            let mins_until = (st_dt - now_naive).num_minutes();
            let trig_dt = st_dt - chrono::Duration::minutes(ev.reminder_min);
            let is_match = if now_naive >= trig_dt {
                true
            } else {
                (trig_dt - now_naive).num_minutes() <= window_min
            };
            if !is_match {
                continue;
            }
            let st_txt = if mins_until <= 0 {
                "进行中".to_string()
            } else {
                format!("{mins_until}分钟后")
            };
            let hhmm = ev.start.split(' ').nth(1).unwrap_or("");
            let line = format!("🔔 {st_txt} · {hhmm} {}", ev.title);
            let replace = match &best {
                Some((prev_m, _)) => mins_until < *prev_m,
                None => true,
            };
            if replace {
                best = Some((mins_until, line));
            }
        }
    }
    best.map(|(_, line)| line)
}

fn split_dt(dt: &str) -> Option<(NaiveDate, &str)> {
    let mut parts = dt.splitn(2, ' ');
    let d = NaiveDate::parse_from_str(parts.next()?, "%Y-%m-%d").ok()?;
    let t = parts.next().unwrap_or("00:00");
    Some((d, t))
}

fn add_months_clamped(base: NaiveDate, months: i32) -> NaiveDate {
    let total = base.year() * 12 + (base.month() as i32 - 1) + months;
    let y = total.div_euclid(12);
    let m = (total.rem_euclid(12) + 1) as u32;
    let dim = days_in_month(y, m);
    let d = base.day().min(dim);
    NaiveDate::from_ymd_opt(y, m, d).unwrap_or(base)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn expand_events_for_window(
    stored: &[StoredEvent],
    win_from: NaiveDate,
    win_to: NaiveDate,
) -> BTreeMap<String, Vec<FlyoutEvent>> {
    let mut by_date: BTreeMap<String, Vec<FlyoutEvent>> = BTreeMap::new();
    for ev in stored {
        let (Some((start_d, start_t)), Some((end_d, end_t))) =
            (split_dt(&ev.start), split_dt(&ev.end))
        else {
            continue;
        };
        let span_days = (end_d - start_d).num_days().max(0);
        let until_d = if ev.recurrence_until.len() == 10 {
            NaiveDate::parse_from_str(&ev.recurrence_until, "%Y-%m-%d").ok()
        } else {
            None
        };
        let eff_to = match until_d {
            Some(u) if u < win_to => u,
            _ => win_to,
        };

        let ex_set = parse_exdates_set(&ev.exdates);

        let mut push_occ = |occ_start: NaiveDate, is_occ: bool| {
            if !ev.recurrence.is_empty() && ex_set.contains(&occ_start) {
                return;
            }
            let occ_end = occ_start + chrono::Duration::days(span_days);
            if occ_end < win_from || occ_start > win_to {
                return;
            }
            let d_from = occ_start.max(win_from);
            let d_to = occ_end.min(win_to);
            let mut cur = d_from;
            let start_str = format!("{} {}", occ_start.format("%Y-%m-%d"), start_t);
            let end_str = format!("{} {}", occ_end.format("%Y-%m-%d"), end_t);
            while cur <= d_to {
                let key = cur.format("%Y-%m-%d").to_string();
                by_date.entry(key).or_default().push(FlyoutEvent {
                    id: ev.id.clone(),
                    title: ev.title.clone(),
                    start: start_str.clone(),
                    end: end_str.clone(),
                    all_day: ev.all_day,
                    category: ev.category.clone(),
                    location: ev.location.clone(),
                    recurrence: ev.recurrence.clone(),
                    is_occurrence: is_occ,
                    reminder_min: ev.reminder_min,
                    status: ev.status.clone(),
                });
                cur += chrono::Duration::days(1);
            }
        };

        if ev.recurrence.is_empty() {
            push_occ(start_d, false);
            continue;
        }

        if ev.recurrence == "lunar_yearly" || ev.recurrence == "lunar_yearly_both" {
            if let Some((base_ly, base_lm, base_ld, base_leap)) = gregorian_to_lunar(start_d) {
                for lstep in 0..205i32 {
                    let target_ly = base_ly + lstep;
                    if target_ly > 2100 {
                        break;
                    }
                    if lstep == 0 {
                        if start_d <= eff_to {
                            push_occ(start_d, false);
                        }
                        if ev.recurrence == "lunar_yearly_both"
                            && !base_leap
                            && lunar_leap_month(base_ly) == base_lm
                        {
                            if let Some(lp_d) = lunar_to_gregorian(base_ly, base_lm, base_ld, true) {
                                if lp_d <= eff_to {
                                    push_occ(lp_d, true);
                                }
                            }
                        }
                    } else {
                        let use_leap = base_leap && lunar_leap_month(target_ly) == base_lm;
                        let Some(occ) = lunar_to_gregorian(target_ly, base_lm, base_ld, use_leap) else {
                            break;
                        };
                        if occ > eff_to {
                            break;
                        }
                        push_occ(occ, true);
                        if ev.recurrence == "lunar_yearly_both"
                            && !base_leap
                            && lunar_leap_month(target_ly) == base_lm
                        {
                            if let Some(lp_d) = lunar_to_gregorian(target_ly, base_lm, base_ld, true) {
                                if lp_d <= eff_to {
                                    push_occ(lp_d, true);
                                }
                            }
                        }
                    }
                }
            } else {
                push_occ(start_d, false);
            }
            continue;
        }

        let mut step = 0usize;
        while step < MAX_RECURRENCE_STEPS {
            let occ = match ev.recurrence.as_str() {
                "daily" => start_d + chrono::Duration::days(step as i64),
                "weekly" => start_d + chrono::Duration::days(step as i64 * 7),
                "weekdays" => start_d + chrono::Duration::days(step as i64),
                "monthly" => add_months_clamped(start_d, step as i32),
                "yearly" => add_months_clamped(start_d, step as i32 * 12),
                _ => {
                    if step == 0 {
                        start_d
                    } else {
                        break;
                    }
                }
            };
            if occ > eff_to {
                break;
            }
            if ev.recurrence == "weekdays"
                && matches!(occ.weekday(), Weekday::Sat | Weekday::Sun)
            {
                step += 1;
                continue;
            }
            push_occ(occ, step > 0);
            step += 1;
        }
    }

    for list in by_date.values_mut() {
        list.sort_by(|a, b| {
            b.all_day
                .cmp(&a.all_day)
                .then_with(|| a.start.cmp(&b.start))
                .then_with(|| a.id.cmp(&b.id))
        });
    }
    by_date
}

/// Try posting a quick event to a running `auto-calendar` HTTP backend on loopback.
/// Returns `None` when no loopback backend is listening.
fn try_http_quick_create(title: &str, start: &str, end: &str) -> Option<Result<(), String>> {
    let port: u16 = std::env::var("AUTO_CALENDAR_DAEMON")
        .ok()
        .and_then(|u| u.rsplit(':').next()?.trim_end_matches('/').parse().ok())
        .unwrap_or(17821);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(120)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(600)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(600)));
    let body = serde_json::json!({
        "title": title,
        "start": start,
        "end": end,
        "notes": "",
        "all_day": false,
        "category": "work",
        "location": "",
        "recurrence": "",
        "recurrence_until": "",
        "reminder_min": 15
    })
    .to_string();
    let req = format!(
        "POST /api/v1/events/create-rich HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(req.as_bytes()).ok()?;
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    let json_part = resp.split("\r\n\r\n").nth(1)?;
    let v: serde_json::Value = serde_json::from_str(json_part).ok()?;
    if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
        Some(Ok(()))
    } else {
        let code = v
            .get("err_code")
            .and_then(|x| x.as_str())
            .unwrap_or("create_failed");
        Some(Err(format!("创建失败 ({code})")))
    }
}

/// Commit a quick event directly to `auto-calendar`'s CALENDAR-002 v2 store
/// following the exact commit order: ① event file → ② identity.json → ③ manifest.json.
/// Refuses to write if `identity.json` is corrupt/incompatible or manifest is missing
/// while event files already exist (fail-closed `recovery_unproven`).
fn commit_v2_quick_event(
    store_dir: &Path,
    title: &str,
    start: &str,
    end: &str,
) -> Result<(), String> {
    let events_dir = store_dir.join("events");
    let identity_path = store_dir.join("identity.json");
    let manifest_path = store_dir.join("manifest.json");

    let has_any_event_file = events_dir
        .read_dir()
        .ok()
        .map(|rd| {
            rd.flatten()
                .any(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
        })
        .unwrap_or(false);

    let (generation, rev_high, seq_high, tombstones, mut manifest_events): (
        u64,
        u64,
        u64,
        Vec<String>,
        Vec<serde_json::Value>,
    ) = if !identity_path.exists() && !manifest_path.exists() {
        if has_any_event_file {
            return Err("日历存储未验证（recovery_unproven），请在完整日历中恢复后再新建".into());
        }
        (1, 0, 0, Vec::new(), Vec::new())
    } else {
        let ident_raw = std::fs::read_to_string(&identity_path).map_err(|_| {
            "日历存储缺少 v2 身份凭证（recovery_unproven），请先打开完整日历迁移".to_string()
        })?;
        let ident: serde_json::Value = serde_json::from_str(&ident_raw).map_err(|_| {
            "日历存储身份凭证损坏（recovery_unproven），拒绝写入".to_string()
        })?;
        if ident.get("schema_version").and_then(|v| v.as_u64()) != Some(2) {
            return Err("日历存储版本不兼容（recovery_unproven），拒绝写入".into());
        }
        let man_raw = std::fs::read_to_string(&manifest_path)
            .map_err(|_| "日历清单缺失（recovery_unproven），请先打开完整日历恢复".to_string())?;
        let man: serde_json::Value = serde_json::from_str(&man_raw)
            .map_err(|_| "日历清单损坏（recovery_unproven），拒绝写入".to_string())?;
        let evs = man
            .get("events")
            .and_then(|v| v.as_array())
            .cloned()
            .ok_or_else(|| "日历清单格式无效（recovery_unproven）".to_string())?;
        let gen = ident
            .get("generation")
            .and_then(|v| v.as_u64())
            .unwrap_or(1);
        let rh = ident
            .get("rev_high")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            .max(man.get("rev").and_then(|v| v.as_u64()).unwrap_or(0));
        let sh = ident
            .get("seq_high")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            .max(
                man.get("next_seq")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1)
                    .saturating_sub(1),
            );
        let tombs: Vec<String> = ident
            .get("tombstones")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        (gen, rh, sh, tombs, evs)
    };

    std::fs::create_dir_all(&events_dir)
        .map_err(|e| format!("无法创建日历目录：{e}"))?;

    let tomb_set: HashSet<&str> = tombstones.iter().map(String::as_str).collect();
    let mut new_seq = seq_high + 1;
    while tomb_set.contains(format!("ev-{new_seq}").as_str()) {
        new_seq += 1;
    }
    let new_rev = rev_high + 1;
    let id = format!("ev-{new_seq}");
    let fname = format!("{id}.r{new_rev:06}.json");

    let now = Local::now();
    let offset_min = now.offset().local_minus_utc() / 60;
    let epoch_ms = now.timestamp_millis().to_string();

    // ① Write immutable per-revision event document.
    let ev_doc = serde_json::json!({
        "id": id,
        "title": title,
        "start": start,
        "end": end,
        "notes": "",
        "created_offset_min": offset_min,
        "created_epoch_ms": epoch_ms,
        "all_day": false,
        "category": "work",
        "location": "",
        "recurrence": "",
        "recurrence_until": "",
        "reminder_min": 15
    });
    std::fs::write(
        events_dir.join(&fname),
        serde_json::to_string(&ev_doc).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("写入事件文件失败：{e}"))?;

    // ② Commit identity.json watermark.
    let ident_doc = serde_json::json!({
        "schema_version": 2,
        "generation": generation,
        "rev_high": new_rev,
        "seq_high": new_seq,
        "tombstones": tombstones,
    });
    std::fs::write(
        &identity_path,
        serde_json::to_string(&ident_doc).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("写入身份凭证失败：{e}"))?;

    // ③ Commit manifest.json visibility pointer.
    manifest_events.push(serde_json::json!({
        "id": id,
        "file": fname,
        "rev": new_rev,
    }));
    let man_doc = serde_json::json!({
        "schema_version": 1,
        "rev": new_rev,
        "next_seq": new_seq + 1,
        "events": manifest_events,
    });
    std::fs::write(
        &manifest_path,
        serde_json::to_string(&man_doc).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("写入清单失败：{e}"))?;

    Ok(())
}

fn category_color(cat: &str) -> Color {
    match cat {
        "meeting" => Color::from_rgb8(14, 165, 233),   // sky
        "personal" => Color::from_rgb8(16, 185, 129),  // emerald
        "important" => Color::from_rgb8(244, 63, 94),  // rose
        "focus" => Color::from_rgb8(245, 158, 11),     // amber
        _ => Color::from_rgb8(99, 102, 241),           // indigo (work)
    }
}

fn category_label(cat: &str) -> &'static str {
    match cat {
        "meeting" => "会议",
        "personal" => "个人",
        "important" => "重要",
        "focus" => "学习",
        _ => "工作",
    }
}

fn recurrence_label(rec: &str) -> &'static str {
    match rec {
        "daily" => "每天",
        "weekly" => "每周",
        "weekdays" => "工作日",
        "monthly" => "每月",
        "yearly" => "每年",
        "lunar_yearly" => "每年农历",
        "lunar_yearly_both" => "每年农历(含闰)",
        _ => "",
    }
}

fn event_time_label(ev: &FlyoutEvent) -> String {
    if ev.all_day {
        return "全天".to_string();
    }
    let st = ev.start.split(' ').nth(1).unwrap_or("");
    let en = ev.end.split(' ').nth(1).unwrap_or("");
    if !st.is_empty() && !en.is_empty() {
        format!("{st}-{en}")
    } else if !st.is_empty() {
        st.to_string()
    } else {
        "全天".to_string()
    }
}

struct Palette {
    card_bg: Color,
    section_bg: Color,
    border: Color,
    fg: Color,
    muted: Color,
    primary: Color,
    primary_fg: Color,
    primary_soft: Color,
    hover_bg: Color,
    input_bg: Color,
    danger_bg: Color,
    danger_fg: Color,
    ok_fg: Color,
}

fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            card_bg: Color::from_rgba8(15, 23, 42, 0.96),
            section_bg: Color::from_rgba8(30, 41, 59, 0.72),
            border: Color::from_rgba8(71, 85, 105, 0.55),
            fg: Color::from_rgb8(241, 245, 249),
            muted: Color::from_rgb8(148, 163, 184),
            primary: Color::from_rgb8(99, 102, 241),
            primary_fg: Color::WHITE,
            primary_soft: Color::from_rgba8(99, 102, 241, 0.22),
            hover_bg: Color::from_rgba8(51, 65, 85, 0.7),
            input_bg: Color::from_rgba8(15, 23, 42, 0.9),
            danger_bg: Color::from_rgba8(127, 29, 29, 0.45),
            danger_fg: Color::from_rgb8(252, 165, 165),
            ok_fg: Color::from_rgb8(52, 211, 153),
        }
    } else {
        Palette {
            card_bg: Color::from_rgba8(255, 255, 255, 0.97),
            section_bg: Color::from_rgb8(248, 250, 252),
            border: Color::from_rgb8(226, 232, 240),
            fg: Color::from_rgb8(15, 23, 42),
            muted: Color::from_rgb8(100, 116, 139),
            primary: Color::from_rgb8(79, 70, 229),
            primary_fg: Color::WHITE,
            primary_soft: Color::from_rgba8(79, 70, 229, 0.12),
            hover_bg: Color::from_rgb8(241, 245, 249),
            input_bg: Color::WHITE,
            danger_bg: Color::from_rgb8(254, 242, 242),
            danger_fg: Color::from_rgb8(185, 28, 28),
            ok_fg: Color::from_rgb8(5, 150, 105),
        }
    }
}

/// Render the Windows-11 / macOS-style bottom-right Calendar & Agenda flyout.
pub(super) fn view_calendar_flyout<'a, M: Clone + 'a>(
    state: &'a CalendarFlyoutState,
    viewport: Size,
    band_h: f32,
    dark: bool,
    map_msg: impl Fn(CalendarFlyoutMsg) -> M + Copy + 'a,
) -> Element<'a, M> {
    let p = palette(dark);
    let rect = flyout_rect(viewport, band_h);
    let now = Local::now();
    let live_clock = format!("{:02}:{:02}:{:02}", now.hour(), now.minute(), now.second());
    let live_date = if state.show_lunar {
        let ltxt = lunar_header_text(now.date_naive());
        if ltxt.is_empty() {
            format_full_cn_date(&now)
        } else {
            format!("{} · {ltxt}", format_full_cn_date(&now))
        }
    } else {
        format_full_cn_date(&now)
    };

    // ── Header: Live clock + full Chinese date + "打开日历" + close ──
    let open_btn = button(text("打开日历").size(12).color(p.primary))
        .on_press(map_msg(CalendarFlyoutMsg::OpenFullApp))
        .padding([5, 10])
        .style(move |_, status| {
            let bg = match status {
                button::Status::Hovered | button::Status::Pressed => p.hover_bg,
                _ => p.primary_soft,
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: p.primary,
                border: Border::default().rounded(8.0),
                ..Default::default()
            }
        });

    let close_btn = button(text("×").size(15).color(p.muted))
        .on_press(map_msg(CalendarFlyoutMsg::Close))
        .padding([3, 8])
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(Background::Color(p.hover_bg)),
            text_color: p.muted,
            border: Border::default().rounded(8.0),
            ..Default::default()
        });

    let header = row![
        column![
            text(live_clock).size(22).color(p.fg),
            text(live_date).size(12).color(p.muted),
        ]
        .spacing(2),
        Space::new().width(Length::Fill),
        open_btn,
        close_btn,
    ]
    .align_y(Alignment::Center)
    .spacing(6);

    // ── Mini Calendar Navigation Bar ──
    let month_title = format!("{}年{}月", state.view_year, state.view_month);
    let ws_label = if state.week_start_sun { "周日起" } else { "周一起" };

    let nav_btn = |label: &'static str, msg: CalendarFlyoutMsg| {
        button(text(label).size(12).color(p.fg))
            .on_press(map_msg(msg))
            .padding([4, 8])
            .style(move |_, status| button::Style {
                background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                    .then_some(Background::Color(p.hover_bg)),
                text_color: p.fg,
                border: Border::default().rounded(6.0),
                ..Default::default()
            })
    };

    let cal_nav = row![
        text(month_title).size(13).color(p.fg),
        Space::new().width(Length::Fill),
        button(text(ws_label).size(10).color(p.muted))
            .on_press(map_msg(CalendarFlyoutMsg::ToggleWeekStart))
            .padding([3, 6])
            .style(move |_, status| button::Style {
                background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                    .then_some(Background::Color(p.hover_bg)),
                text_color: p.muted,
                border: Border::default().rounded(6.0),
                ..Default::default()
            }),
        nav_btn("‹", CalendarFlyoutMsg::PrevMonth),
        button(text("今").size(11).color(p.primary))
            .on_press(map_msg(CalendarFlyoutMsg::GoToday))
            .padding([4, 8])
            .style(move |_, status| button::Style {
                background: Some(Background::Color(match status {
                    button::Status::Hovered | button::Status::Pressed => p.hover_bg,
                    _ => p.primary_soft,
                })),
                text_color: p.primary,
                border: Border::default().rounded(6.0),
                ..Default::default()
            }),
        nav_btn("›", CalendarFlyoutMsg::NextMonth),
    ]
    .align_y(Alignment::Center)
    .spacing(4);

    // ── Weekday header ──
    let wds: [&str; 7] = if state.week_start_sun {
        ["日", "一", "二", "三", "四", "五", "六"]
    } else {
        ["一", "二", "三", "四", "五", "六", "日"]
    };
    let mut wd_row = iced::widget::Row::new().spacing(2).width(Length::Fill);
    for wd in wds {
        wd_row = wd_row.push(
            container(text(wd).size(11).color(p.muted))
                .width(Length::Fill)
                .align_x(Alignment::Center)
                .padding([2, 0]),
        );
    }

    // ── 6x7 Mini Month Grid ──
    let cells = state.build_cells();
    let mut grid_col = iced::widget::Column::new().spacing(2).width(Length::Fill);
    for week in cells.chunks(7) {
        let mut wrow = iced::widget::Row::new().spacing(2).width(Length::Fill);
        for cell in week {
            let is_sel = cell.is_selected;
            let is_today = cell.is_today;
            let is_other = cell.is_other_month;
            let has_ev = cell.event_count > 0;
            let date_arg = cell.date_str.clone();

            let num_color = if is_sel {
                p.primary_fg
            } else if is_today {
                p.primary
            } else if is_other {
                Color { a: 0.42, ..p.muted }
            } else {
                p.fg
            };
            let dot_color = if is_sel {
                p.primary_fg
            } else if has_ev {
                p.primary
            } else {
                Color::TRANSPARENT
            };

            let lunar_color = if is_sel {
                Color { a: 0.90, ..p.primary_fg }
            } else if cell.holiday_kind == "rest" {
                Color::from_rgb8(16, 185, 129)
            } else if cell.holiday_kind == "work" {
                Color::from_rgb8(244, 63, 94)
            } else if cell.lunar_highlight {
                p.primary
            } else if is_other {
                Color { a: 0.34, ..p.muted }
            } else {
                Color { a: 0.72, ..p.muted }
            };

            let sub_text = if !cell.lunar_label.is_empty() {
                if has_ev {
                    format!("{}•", cell.lunar_label)
                } else {
                    cell.lunar_label.clone()
                }
            } else if has_ev {
                "•".to_string()
            } else {
                " ".to_string()
            };
            let sub_color = if !cell.lunar_label.is_empty() {
                lunar_color
            } else {
                dot_color
            };

            let cell_body = column![
                text(cell.day_num.to_string()).size(12).color(num_color),
                text(sub_text).size(9).color(sub_color),
            ]
            .align_x(Alignment::Center)
            .spacing(0);

            let btn = button(
                container(cell_body)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([3, 0])
            .on_press(map_msg(CalendarFlyoutMsg::SelectDate(date_arg)))
            .style(move |_, status| {
                let bg = if is_sel {
                    Some(Background::Color(p.primary))
                } else if is_today {
                    Some(Background::Color(p.primary_soft))
                } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    Some(Background::Color(p.hover_bg))
                } else {
                    None
                };
                button::Style {
                    background: bg,
                    text_color: num_color,
                    border: Border::default().rounded(8.0),
                    ..Default::default()
                }
            });
            wrow = wrow.push(btn);
        }
        grid_col = grid_col.push(wrow);
    }

    let calendar_section = container(column![cal_nav, wd_row, grid_col].spacing(6))
        .width(Length::Fill)
        .padding(10)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.section_bg)),
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        });

    // ── Selected Date Agenda List ──
    let day_events = state
        .events_by_date
        .get(&state.selected_date)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let agenda_title = format!("{} 行程", state.selected_date);
    let agenda_count = format!("{} 条", day_events.len());
    let agenda_header = row![
        text(agenda_title).size(12).color(p.fg),
        Space::new().width(Length::Fill),
        text(agenda_count).size(11).color(p.muted),
    ]
    .align_y(Alignment::Center);

    let mut ev_col = iced::widget::Column::new().spacing(6).width(Length::Fill);
    if day_events.is_empty() {
        ev_col = ev_col.push(
            container(text("当日暂无日程安排").size(12).color(p.muted))
                .width(Length::Fill)
                .padding([12, 0])
                .align_x(Alignment::Center),
        );
    } else {
        for ev in day_events {
            let accent = category_color(&ev.category);
            let time_txt = event_time_label(ev);
            let cat_txt = category_label(&ev.category);
            let rec_txt = recurrence_label(&ev.recurrence);

            let mut meta = row![
                text(time_txt).size(11).color(accent),
                text(format!("· {cat_txt}")).size(11).color(p.muted),
            ]
            .spacing(5)
            .align_y(Alignment::Center);
            if !rec_txt.is_empty() {
                meta = meta.push(text(format!("↻ {rec_txt}")).size(10).color(p.primary));
            }
            if !ev.location.is_empty() {
                meta = meta.push(text(ev.location.clone()).size(10).color(p.muted));
            }

            let strip = container(Space::new())
                .width(Length::Fixed(3.0))
                .height(Length::Fixed(28.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(accent)),
                    border: Border::default().rounded(2.0),
                    ..Default::default()
                });

            let item_card = container(
                row![
                    strip,
                    column![text(ev.title.clone()).size(12).color(p.fg), meta].spacing(2),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([6, 8])
            .style(move |_| container::Style {
                background: Some(Background::Color(p.card_bg)),
                border: Border {
                    color: p.border,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            });
            ev_col = ev_col.push(item_card);
        }
    }

    let agenda_scroll = scrollable(ev_col)
        .width(Length::Fill)
        .height(Length::Fill);

    // ── Quick Add Input Row ──
    let quick_input = text_input("快速添加当日日程（回车保存）…", &state.quick_title)
        .on_input(move |v| map_msg(CalendarFlyoutMsg::QuickTitleChanged(v)))
        .on_submit(map_msg(CalendarFlyoutMsg::QuickCreate))
        .size(12)
        .padding([6, 8])
        .width(Length::Fill)
        .style(move |_, status| {
            let focused = matches!(status, text_input::Status::Focused { .. });
            text_input::Style {
                background: Background::Color(p.input_bg),
                border: Border {
                    color: if focused { p.primary } else { p.border },
                    width: 1.0,
                    radius: 8.0.into(),
                },
                icon: Color::TRANSPARENT,
                placeholder: p.muted,
                value: p.fg,
                selection: p.primary_soft,
            }
        });

    let add_btn = button(text("+ 添加").size(12).color(p.primary_fg))
        .on_press(map_msg(CalendarFlyoutMsg::QuickCreate))
        .padding([6, 10])
        .style(move |_, status| {
            let bg = match status {
                button::Status::Hovered | button::Status::Pressed => Color { a: 0.88, ..p.primary },
                _ => p.primary,
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: p.primary_fg,
                border: Border::default().rounded(8.0),
                ..Default::default()
            }
        });

    let mut agenda_col = column![agenda_header, agenda_scroll].spacing(6);
    if !state.status_err.is_empty() {
        agenda_col = agenda_col.push(
            container(text(state.status_err.clone()).size(11).color(p.danger_fg))
                .width(Length::Fill)
                .padding([5, 8])
                .style(move |_| container::Style {
                    background: Some(Background::Color(p.danger_bg)),
                    border: Border::default().rounded(6.0),
                    ..Default::default()
                }),
        );
    } else if !state.status_ok.is_empty() {
        agenda_col = agenda_col.push(text(state.status_ok.clone()).size(11).color(p.ok_fg));
    }
    agenda_col = agenda_col.push(
        row![quick_input, add_btn]
            .spacing(6)
            .align_y(Alignment::Center),
    );

    let agenda_section = container(agenda_col)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(10)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.section_bg)),
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        });

    let mut root_col = column![header].spacing(10);
    if let Some(ref banner) = state.due_reminder {
        let amber_bg = if dark {
            Color::from_rgba8(245, 158, 11, 0.16)
        } else {
            Color::from_rgba8(245, 158, 11, 0.14)
        };
        let amber_border = Color::from_rgba8(245, 158, 11, 0.45);
        let amber_fg = if dark {
            Color::from_rgb8(251, 191, 36)
        } else {
            Color::from_rgb8(180, 83, 9)
        };
        root_col = root_col.push(
            container(text(banner.clone()).size(11).color(amber_fg))
                .width(Length::Fill)
                .padding([6, 10])
                .style(move |_| container::Style {
                    background: Some(Background::Color(amber_bg)),
                    border: Border {
                        color: amber_border,
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                }),
        );
    }
    root_col = root_col.push(calendar_section).push(agenda_section);

    let card = container(root_col)
        .width(Length::Fixed(rect.w))
        .height(Length::Fixed(rect.h))
        .padding(12)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.card_bg)),
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 14.0.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba8(0, 0, 0, if dark { 0.45 } else { 0.16 }),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 24.0,
            },
            ..Default::default()
        });

    // Anchor bottom-right right above the taskbar band.
    container(
        column![
            Space::new().height(Length::Fill),
            row![
                Space::new().width(Length::Fill),
                card,
                Space::new().width(Length::Fixed(FLYOUT_RIGHT_MARGIN)),
            ],
            Space::new().height(Length::Fixed(band_h + FLYOUT_BOTTOM_GAP)),
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "auto_cal_flyout_{tag}_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn quick_create_commits_v2_store_and_reloads() {
        let root = temp_root("v2_commit");
        let store_dir = root.join("store");
        commit_v2_quick_event(&store_dir, "团队周会", "2026-12-25 09:00", "2026-12-25 10:00")
            .expect("fresh store v2 commit");
        commit_v2_quick_event(&store_dir, "代码评审", "2026-12-25 14:00", "2026-12-25 15:00")
            .expect("second commit increments watermark");

        let ident: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(store_dir.join("identity.json")).unwrap())
                .unwrap();
        assert_eq!(ident["schema_version"], 2);
        assert_eq!(ident["rev_high"], 2);
        assert_eq!(ident["seq_high"], 2);

        let mut st = CalendarFlyoutState::with_data_root(
            root.clone(),
            NaiveDate::from_ymd_opt(2026, 12, 25).unwrap(),
        );
        st.refresh_from_store(true);
        assert!(!st.recovery_unproven);
        let evs = st.events_by_date.get("2026-12-25").expect("events on selected day");
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].title, "团队周会");
        assert_eq!(evs[1].title, "代码评审");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unproven_store_refuses_quick_create_and_reads_safely() {
        let root = temp_root("unproven");
        let store_dir = root.join("store");
        std::fs::create_dir_all(store_dir.join("events")).unwrap();
        std::fs::write(store_dir.join("identity.json"), r#"{"schema_version":99}"#).unwrap();
        std::fs::write(
            store_dir.join("events/ev-1.r000001.json"),
            r#"{"id":"ev-1","title":"Preserve Me","start":"2026-12-25 10:00","end":"2026-12-25 11:00"}"#,
        )
        .unwrap();

        let err = commit_v2_quick_event(&store_dir, "Blocked", "2026-12-25 09:00", "2026-12-25 10:00")
            .unwrap_err();
        assert!(err.contains("recovery_unproven"), "{err}");

        let (evs, unproven) = read_calendar_store(&store_dir);
        assert!(unproven);
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].title, "Preserve Me");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn recurrence_expands_weekdays_and_month_end_clamping() {
        let stored = vec![
            StoredEvent {
                id: "ev-1".into(),
                title: "站会".into(),
                start: "2026-12-21 09:30".into(),
                end: "2026-12-21 10:00".into(),
                notes: String::new(),
                all_day: false,
                category: "meeting".into(),
                location: "线上".into(),
                recurrence: "weekdays".into(),
                recurrence_until: "2026-12-28".into(),
                exdates: String::new(),
                reminder_min: -1,
                status: "planned".into(),
            },
            StoredEvent {
                id: "ev-2".into(),
                title: "月末盘点".into(),
                start: "2026-01-31 16:00".into(),
                end: "2026-01-31 17:00".into(),
                notes: String::new(),
                all_day: false,
                category: "work".into(),
                location: String::new(),
                recurrence: "monthly".into(),
                recurrence_until: "2026-03-31".into(),
                exdates: String::new(),
                reminder_min: -1,
                status: "planned".into(),
            },
        ];

        let dec = expand_events_for_window(
            &stored,
            NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        );
        // Mon 21..Fri 25 + Mon 28 = 6 weekday occurrences; Sat 26 & Sun 27 skipped.
        assert!(dec.contains_key("2026-12-21"));
        assert!(dec.contains_key("2026-12-25"));
        assert!(!dec.contains_key("2026-12-26"));
        assert!(!dec.contains_key("2026-12-27"));
        assert!(dec.contains_key("2026-12-28"));
        assert!(!dec.contains_key("2026-12-29"));

        let feb = expand_events_for_window(
            &stored,
            NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 3, 31).unwrap(),
        );
        assert!(feb.contains_key("2026-02-28"), "Jan 31 clamped to Feb 28");
        assert!(feb.contains_key("2026-03-31"), "March restores day 31");
    }

    #[test]
    fn flyout_rect_stays_anchored_above_taskbar_on_right() {
        let vp = Size::new(1440.0, 900.0);
        let r = flyout_rect(vp, 56.0);
        assert_eq!(r.w, FLYOUT_W);
        assert!((r.x + r.w - (vp.width - FLYOUT_RIGHT_MARGIN)).abs() < 0.5);
        assert!((r.y + r.h - (vp.height - 56.0 - FLYOUT_BOTTOM_GAP)).abs() < 0.5);
    }

    #[test]
    fn lunar_calendar_and_lunar_yearly_recurrence_expand_accurately() {
        let chuxi = NaiveDate::from_ymd_opt(2026, 2, 16).unwrap();
        assert_eq!(gregorian_to_lunar(chuxi), Some((2025, 12, 29, false)));
        assert_eq!(lunar_short_label(chuxi), ("除夕".to_string(), true));

        let cny = NaiveDate::from_ymd_opt(2026, 2, 17).unwrap();
        assert_eq!(gregorian_to_lunar(cny), Some((2026, 1, 1, false)));
        assert_eq!(lunar_short_label(cny), ("春节".to_string(), true));
        assert_eq!(cn_holiday_kind(cny), "rest");

        let leap = NaiveDate::from_ymd_opt(2025, 7, 25).unwrap();
        assert_eq!(gregorian_to_lunar(leap), Some((2025, 6, 1, true)));
        assert_eq!(lunar_to_gregorian(2025, 6, 1, true), Some(leap));

        let solstice = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        assert_eq!(solar_term_of(solstice), "冬至");

        let stored = vec![
            StoredEvent {
                id: "ev-lunar-1".into(),
                title: "农历团圆饭".into(),
                start: "2025-01-29 18:00".into(),
                end: "2025-01-29 20:00".into(),
                notes: String::new(),
                all_day: false,
                category: "personal".into(),
                location: String::new(),
                recurrence: "lunar_yearly".into(),
                recurrence_until: "2027-12-31".into(),
                exdates: String::new(),
                reminder_min: -1,
                status: "planned".into(),
            },
            StoredEvent {
                id: "ev-lunar-2".into(),
                title: "除夕守岁".into(),
                start: "2024-02-09 20:00".into(),
                end: "2024-02-09 23:00".into(),
                notes: String::new(),
                all_day: false,
                category: "important".into(),
                location: String::new(),
                recurrence: "lunar_yearly".into(),
                recurrence_until: "2026-12-31".into(),
                exdates: String::new(),
                reminder_min: -1,
                status: "planned".into(),
            },
        ];
        let feb26 = expand_events_for_window(
            &stored,
            NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 2, 28).unwrap(),
        );
        assert!(feb26.contains_key("2026-02-17"), "2026 lunar 1-1 = Feb 17");
        assert!(feb26.contains_key("2026-02-16"), "2023 lunar 12-30 clamped to 2025 lunar 12-29 = Feb 16");
    }

    #[test]
    fn exdates_skip_and_due_reminder_detection() {
        let stored = vec![
            StoredEvent {
                id: "ev-ex-1".into(),
                title: "每日同步".into(),
                start: "2026-12-21 09:30".into(),
                end: "2026-12-21 10:00".into(),
                notes: String::new(),
                all_day: false,
                category: "meeting".into(),
                location: String::new(),
                recurrence: "daily".into(),
                recurrence_until: "2026-12-24".into(),
                exdates: "2026-12-22".into(),
                reminder_min: 15,
                status: "planned".into(),
            },
        ];
        let win = expand_events_for_window(
            &stored,
            NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 24).unwrap(),
        );
        assert!(win.contains_key("2026-12-21"));
        assert!(!win.contains_key("2026-12-22"), "EXDATE must skip 2026-12-22");
        assert!(win.contains_key("2026-12-23"));
        assert!(win.contains_key("2026-12-24"));

        // At 2026-12-23 09:20 (10 min before 09:30, reminder_min=15), reminder is due.
        let now_dt = NaiveDateTime::new(
            NaiveDate::from_ymd_opt(2026, 12, 23).unwrap(),
            NaiveTime::from_hms_opt(9, 20, 0).unwrap(),
        );
        let mut dismissed = HashSet::new();
        let banner = compute_top_due_reminder(&stored, &dismissed, now_dt, 60);
        assert!(banner.as_deref().unwrap_or("").contains("每日同步"), "{banner:?}");

        // Once dismissed, it disappears.
        dismissed.insert("ev-ex-1@2026-12-23 09:30".to_string());
        let after = compute_top_due_reminder(&stored, &dismissed, now_dt, 60);
        assert!(after.is_none(), "{after:?}");
    }

    #[test]
    fn index_fast_path_reads_synced_events_and_falls_back_when_stale() {
        let root = temp_root("index_fast_path");
        let store_dir = root.join("store");
        commit_v2_quick_event(&store_dir, "本地日程", "2026-12-26 10:00", "2026-12-26 11:00")
            .expect("commit");
        // Write a fresh index-v1.json at rev=1 including a subscribed event entry
        let idx = serde_json::json!({
            "schema_version": 1,
            "rev": 1,
            "corrupt": 0,
            "items": [
                {
                    "id": "ev-1",
                    "title": "索引命中日程",
                    "start": "2026-12-26 10:00",
                    "end": "2026-12-26 11:00",
                    "category": "work",
                    "reminder_min": 15,
                    "status": "planned"
                }
            ]
        });
        std::fs::write(store_dir.join("index-v1.json"), idx.to_string()).unwrap();
        let (evs, unproven) = read_calendar_store(&store_dir);
        assert!(!unproven);
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].title, "索引命中日程");

        // Stale index (rev=0 != manifest rev=1) falls back transparently to event file
        let stale = serde_json::json!({"schema_version": 1, "rev": 0, "items": []});
        std::fs::write(store_dir.join("index-v1.json"), stale.to_string()).unwrap();
        let (evs2, unproven2) = read_calendar_store(&store_dir);
        assert!(!unproven2);
        assert_eq!(evs2.len(), 1);
        assert_eq!(evs2[0].title, "本地日程");
        let _ = std::fs::remove_dir_all(&root);
    }
}

// ── CALENDAR-005 (v0.2.0): Offline Lunar, Solar Terms & CN Holidays (1900–2100) ──

const LUNAR_INFO: [u32; 201] = [
    0x04bd8,0x04ae0,0x0a570,0x054d5,0x0d260,0x0d950,0x16554,0x056a0,0x09ad0,0x055d2,
    0x04ae0,0x0a5b6,0x0a4d0,0x0d250,0x1d255,0x0b540,0x0d6a0,0x0ada2,0x095b0,0x14977,
    0x04970,0x0a4b0,0x0b4b5,0x06a50,0x06d40,0x1ab54,0x02b60,0x09570,0x052f2,0x04970,
    0x06566,0x0d4a0,0x0ea50,0x06e95,0x05ad0,0x02b60,0x186e3,0x092e0,0x1c8d7,0x0c950,
    0x0d4a0,0x1d8a6,0x0b550,0x056a0,0x1a5b4,0x025d0,0x092d0,0x0d2b2,0x0a950,0x0b557,
    0x06ca0,0x0b550,0x15355,0x04da0,0x0a5b0,0x14573,0x052b0,0x0a9a8,0x0e950,0x06aa0,
    0x0aea6,0x0ab50,0x04b60,0x0aae4,0x0a570,0x05260,0x0f263,0x0d950,0x05b57,0x056a0,
    0x096d0,0x04dd5,0x04ad0,0x0a4d0,0x0d4d4,0x0d250,0x0d558,0x0b540,0x0b6a0,0x195a6,
    0x095b0,0x049b0,0x0a974,0x0a4b0,0x0b27a,0x06a50,0x06d40,0x0af46,0x0ab60,0x09570,
    0x04af5,0x04970,0x064b0,0x074a3,0x0ea50,0x06b58,0x055c0,0x0ab60,0x096d5,0x092e0,
    0x0c960,0x0d954,0x0d4a0,0x0da50,0x07552,0x056a0,0x0abb7,0x025d0,0x092d0,0x0cab5,
    0x0a950,0x0b4a0,0x0baa4,0x0ad50,0x055d9,0x04ba0,0x0a5b0,0x15176,0x052b0,0x0a930,
    0x07954,0x06aa0,0x0ad50,0x05b52,0x04b60,0x0a6e6,0x0a4e0,0x0d260,0x0ea65,0x0d530,
    0x05aa0,0x076a3,0x096d0,0x04afb,0x04ad0,0x0a4d0,0x1d0b6,0x0d250,0x0d520,0x0dd45,
    0x0b5a0,0x056d0,0x055b2,0x049b0,0x0a577,0x0a4b0,0x0aa50,0x1b255,0x06d20,0x0ada0,
    0x14b63,0x09370,0x049f8,0x04970,0x064b0,0x168a6,0x0ea50,0x06b20,0x1a6c4,0x0aae0,
    0x0a2e0,0x0d2e3,0x0c960,0x0d557,0x0d4a0,0x0da50,0x05d55,0x056a0,0x0a6d0,0x055d4,
    0x052d0,0x0a9b8,0x0a950,0x0b4a0,0x0b6a6,0x0ad50,0x055a0,0x0aba4,0x0a5b0,0x052b0,
    0x0b273,0x06930,0x07337,0x06aa0,0x0ad50,0x14b55,0x04b60,0x0a570,0x054e4,0x0d160,
    0x0e968,0x0d520,0x0daa0,0x16aa6,0x056d0,0x04ae0,0x0a9d4,0x0a2d0,0x0d150,0x0f252,
    0x0d520,
];

fn lunar_leap_month(ly: i32) -> u32 {
    if !(1900..=2100).contains(&ly) {
        return 0;
    }
    LUNAR_INFO[(ly - 1900) as usize] & 0xf
}

fn lunar_leap_days(ly: i32) -> i64 {
    if lunar_leap_month(ly) == 0 {
        0
    } else if (LUNAR_INFO[(ly - 1900) as usize] & 0x10000) != 0 {
        30
    } else {
        29
    }
}

fn lunar_month_days(ly: i32, lm: u32) -> i64 {
    if !(1900..=2100).contains(&ly) || !(1..=12).contains(&lm) {
        return 29;
    }
    if (LUNAR_INFO[(ly - 1900) as usize] & (0x10000 >> lm)) != 0 {
        30
    } else {
        29
    }
}

fn lunar_year_days(ly: i32) -> i64 {
    let info = LUNAR_INFO[(ly - 1900) as usize];
    let mut sum = 348i64;
    for m in 1..=12u32 {
        if (info & (0x10000 >> m)) != 0 {
            sum += 1;
        }
    }
    sum + lunar_leap_days(ly)
}

fn gregorian_to_lunar(date: NaiveDate) -> Option<(i32, u32, u32, bool)> {
    let base = NaiveDate::from_ymd_opt(1900, 1, 31)?;
    let mut offset = (date - base).num_days();
    if offset < 0 || date.year() > 2100 {
        return None;
    }
    let mut ly = 1900i32;
    while ly < 2100 {
        let yd = lunar_year_days(ly);
        if offset < yd {
            break;
        }
        offset -= yd;
        ly += 1;
    }
    let lp = lunar_leap_month(ly);
    for lm in 1..=12u32 {
        let md = lunar_month_days(ly, lm);
        if offset < md {
            return Some((ly, lm, (offset + 1) as u32, false));
        }
        offset -= md;
        if lm == lp {
            let lpd = lunar_leap_days(ly);
            if offset < lpd {
                return Some((ly, lm, (offset + 1) as u32, true));
            }
            offset -= lpd;
        }
    }
    None
}

fn lunar_to_gregorian(ly: i32, lm: u32, ld: u32, is_leap: bool) -> Option<NaiveDate> {
    if !(1900..=2100).contains(&ly) || !(1..=12).contains(&lm) || ld == 0 {
        return None;
    }
    let mut offset = 0i64;
    for y in 1900..ly {
        offset += lunar_year_days(y);
    }
    let lp = lunar_leap_month(ly);
    for m in 1..lm {
        offset += lunar_month_days(ly, m);
        if m == lp {
            offset += lunar_leap_days(ly);
        }
    }
    let mut max_d = lunar_month_days(ly, lm);
    if is_leap && lm == lp {
        offset += max_d;
        max_d = lunar_leap_days(ly);
    }
    let d = (ld as i64).min(max_d);
    let base = NaiveDate::from_ymd_opt(1900, 1, 31)?;
    base.checked_add_signed(chrono::Duration::days(offset + d - 1))
}

fn solar_term_of(date: NaiveDate) -> &'static str {
    let yy = date.year();
    if !(1900..=2100).contains(&yy) {
        return "";
    }
    const TERM_INFO: [i64; 24] = [
        0, 21208, 42467, 63836, 85337, 107014, 128867, 150921,
        173149, 195551, 218072, 240693, 263343, 285989, 308563, 331033,
        353350, 375494, 397447, 419210, 440795, 462224, 483532, 504758,
    ];
    const TERM_NAMES: [&str; 24] = [
        "小寒", "大寒", "立春", "雨水", "惊蛰", "春分", "清明", "谷雨",
        "立夏", "小满", "芒种", "夏至", "小暑", "大暑", "立秋", "处暑",
        "白露", "秋分", "寒露", "霜降", "立冬", "小雪", "大雪", "冬至",
    ];
    let Some(base) = NaiveDate::from_ymd_opt(1900, 1, 6) else {
        return "";
    };
    let dy = (yy - 1900) as i64;
    let idx0 = ((date.month() - 1) * 2) as usize;
    for idx in [idx0, idx0 + 1] {
        let mins = dy * 525_948 + (dy * 766) / 1000 + TERM_INFO[idx] + 125;
        if let Some(td) = base.checked_add_signed(chrono::Duration::days(mins / 1440)) {
            if td == date {
                return TERM_NAMES[idx];
            }
        }
    }
    ""
}

fn lunar_month_zh(lm: u32, is_leap: bool) -> String {
    const M: [&str; 12] = [
        "正月", "二月", "三月", "四月", "五月", "六月",
        "七月", "八月", "九月", "十月", "冬月", "腊月",
    ];
    if !(1..=12).contains(&lm) {
        return String::new();
    }
    if is_leap {
        format!("闰{}", M[(lm - 1) as usize])
    } else {
        M[(lm - 1) as usize].to_string()
    }
}

fn lunar_day_zh(ld: u32) -> &'static str {
    const D: [&str; 30] = [
        "初一", "初二", "初三", "初四", "初五", "初六", "初七", "初八", "初九", "初十",
        "十一", "十二", "十三", "十四", "十五", "十六", "十七", "十八", "十九", "二十",
        "廿一", "廿二", "廿三", "廿四", "廿五", "廿六", "廿七", "廿八", "廿九", "三十",
    ];
    if (1..=30).contains(&ld) {
        D[(ld - 1) as usize]
    } else {
        ""
    }
}

fn lunar_short_label(date: NaiveDate) -> (String, bool) {
    let l = gregorian_to_lunar(date);
    if let Some((ly, lm, ld, is_leap)) = l {
        if !is_leap {
            match (lm, ld) {
                (1, 1) => return ("春节".into(), true),
                (1, 15) => return ("元宵".into(), true),
                (5, 5) => return ("端午".into(), true),
                (8, 15) => return ("中秋".into(), true),
                (9, 9) => return ("重阳".into(), true),
                (12, d) if d as i64 == lunar_month_days(ly, 12) => return ("除夕".into(), true),
                _ => {}
            }
        }
    }
    match (date.month(), date.day()) {
        (1, 1) => return ("元旦".into(), true),
        (5, 1) => return ("劳动".into(), true),
        (10, 1) => return ("国庆".into(), true),
        _ => {}
    }
    let st = solar_term_of(date);
    if !st.is_empty() {
        return (st.into(), true);
    }
    if let Some((_, lm, ld, is_leap)) = l {
        if ld == 1 {
            return (lunar_month_zh(lm, is_leap), false);
        }
        return (lunar_day_zh(ld).into(), false);
    }
    (String::new(), false)
}

fn lunar_header_text(date: NaiveDate) -> String {
    let Some((ly, lm, ld, is_leap)) = gregorian_to_lunar(date) else {
        return String::new();
    };
    const GAN: [&str; 10] = ["甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "壬", "癸"];
    const ZHI: [&str; 12] = ["子", "丑", "寅", "卯", "辰", "巳", "午", "未", "申", "酉", "戌", "亥"];
    const SX: [&str; 12] = ["鼠", "牛", "虎", "兔", "龙", "蛇", "马", "羊", "猴", "鸡", "狗", "猪"];
    let idx = (ly - 4).rem_euclid(60) as usize;
    let base = format!(
        "{}{}{}年 {}{}",
        GAN[idx % 10],
        ZHI[idx % 12],
        SX[idx % 12],
        lunar_month_zh(lm, is_leap),
        lunar_day_zh(ld)
    );
    let st = solar_term_of(date);
    if !st.is_empty() {
        format!("{base} · {st}")
    } else {
        base
    }
}

fn cn_holiday_kind(date: NaiveDate) -> &'static str {
    let ymd = date.year() * 10000 + date.month() as i32 * 100 + date.day() as i32;
    if ymd == 20250101
        || (20250128..=20250204).contains(&ymd)
        || (20250404..=20250406).contains(&ymd)
        || (20250501..=20250505).contains(&ymd)
        || (20250531..=20250602).contains(&ymd)
        || (20251001..=20251008).contains(&ymd)
        || (20260101..=20260103).contains(&ymd)
        || (20260215..=20260223).contains(&ymd)
        || (20260404..=20260406).contains(&ymd)
        || (20260501..=20260505).contains(&ymd)
        || (20260619..=20260621).contains(&ymd)
        || (20260925..=20260927).contains(&ymd)
        || (20261001..=20261007).contains(&ymd)
        || (20270101..=20270103).contains(&ymd)
        || (20270205..=20270211).contains(&ymd)
        || (20270403..=20270405).contains(&ymd)
        || (20270501..=20270505).contains(&ymd)
        || (20270609..=20270611).contains(&ymd)
        || ymd == 20270915
        || (20271001..=20271007).contains(&ymd)
    {
        return "rest";
    }
    if matches!(
        ymd,
        20250126 | 20250208 | 20250427 | 20250928 | 20251011
            | 20260104 | 20260214 | 20260228 | 20260509 | 20260920 | 20261010
    ) {
        return "work";
    }
    ""
}
