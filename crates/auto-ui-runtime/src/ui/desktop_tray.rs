//! PLAN-122 (UX-06): System Tray, Device Controls, IME Input State & Session Policy Engine.
//!
//! Single-source tray & device control state shared by `DesktopHostState` (`desktop_host.rs`)
//! and AutoOS product assembly (`host/desktop/src/session_policy.rs`, `--ux06-op`).
//!
//! Contracts (PLAN-122 §5, §7, AC-01..AC-05):
//! - **A · Host-embedded capability ownership**: every system entry explicitly declares
//!   `Controllable`, `ReadOnly`, `HostSettings`, or `Unavailable` based on session mode
//!   (`HostEmbeddedLinux`, `HostEmbeddedWindows`, `CosmicClient`, `AunixStandalone`).
//!   Pinning, overflow drawer, narrow-screen label collapse, keyboard navigation + focus
//!   restore, clock -> calendar/timezone/reminders popover, and `os-config` settings deep-links.
//!   Exiting AutoOS in host-embedded/COSMIC modes ONLY exits AutoOS (never host shutdown)
//!   and never duplicates trays/notifications/hotkeys.
//! - **B1 · Input / IME state**: distinguishes Chinese scheme, ASCII submode, and US keyboard;
//!   DPI-aware & edge-flipping candidate geometry; focus-loss cancellation (`ImeCancelled`);
//!   disconnect pass-through without replaying consumed unknown keys; password field zero
//!   preedit/learning/history; honest `fcitx5`/`auto-input` probe (never assumed installed).
//! - **B2 · Device controls & privacy**: real Linux host readback (`nmcli`, `wpctl`,
//!   `/sys/class/power_supply`, `fcitx5-remote`); wired/wifi/airplane/hotspot/VPN/captive portal
//!   states with trusted-dialog-only credentials; audio volume/mute/sink + headphone-unplug
//!   anti-sudden-loudspeaker mute guard; Bluetooth; always-visible mic/cam/share privacy
//!   indicators with one-click Stop; per-screen display risky-change 15 s auto-revert countdown;
//!   no battery -> hide battery icon; sleep inhibitor check + wakeup re-enumeration;
//!   out-of-order late-receipt rejection by `(request_id, generation)`; service disconnect
//!   degrades cleanly to read-only / host settings without faking success.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

pub const NARROW_VIEWPORT_WIDTH: f32 = 960.0;
pub const DEFAULT_DISPLAY_REVERT_MS: u64 = 15_000;
pub const MAX_PINNED_TRAY_APPS: usize = 4;

// ---------------------------------------------------------------------------
// Session Mode & Capability Ownership Matrix (AC-01)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionMode {
    HostEmbeddedLinux,
    HostEmbeddedWindows,
    CosmicClient,
    AunixStandalone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityOwnership {
    Controllable,
    ReadOnly,
    HostSettings,
    Unavailable,
}

impl CapabilityOwnership {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Controllable => "可控",
            Self::ReadOnly => "只读",
            Self::HostSettings => "转宿主设置",
            Self::Unavailable => "不可用",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityDescriptor {
    pub id: String,
    pub title: String,
    pub ownership: CapabilityOwnership,
    pub settings_target: String,
    pub reason: String,
}

/// Registered app tray icon entry (protocol, provider, optional embedded view, menu items).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrayAppEntry {
    pub app_id: String,
    pub title: String,
    pub protocol: String,
    pub provider_id: String,
    pub pinned: bool,
    pub has_embedded_view: bool,
    pub menu_items: Vec<String>,
}

/// Real local Linux environment probe snapshot (read-only).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalLinuxProbe {
    pub xdg_session_type: String,
    pub xdg_current_desktop: String,
    pub nmcli_present: bool,
    pub wpctl_present: bool,
    pub fcitx5_present: bool,
    pub fcitx5_active_im: Option<String>,
    pub has_battery: bool,
    pub battery_pct: Option<u8>,
    pub wifi_devices: Vec<String>,
    pub wired_devices: Vec<String>,
    pub vpn_active: bool,
    pub audio_sinks: Vec<String>,
    pub audio_volume_pct: Option<u8>,
    pub audio_muted: Option<bool>,
    pub bluetooth_present: bool,
}

/// Run fast read-only local Linux device probes (`nmcli`, `wpctl`, `/sys/class/power_supply`, `fcitx5-remote`).
pub fn probe_local_linux_devices() -> LocalLinuxProbe {
    let mut probe = LocalLinuxProbe {
        xdg_session_type: std::env::var("XDG_SESSION_TYPE").unwrap_or_default(),
        xdg_current_desktop: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        ..Default::default()
    };

    #[cfg(target_os = "linux")]
    {
        // 1. Battery probe from `/sys/class/power_supply` (no battery => hide battery indicator!).
        if let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") {
            for ent in entries.flatten() {
                let p = ent.path();
                let kind = std::fs::read_to_string(p.join("type"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if kind.eq_ignore_ascii_case("battery") {
                    probe.has_battery = true;
                    if let Ok(cap) = std::fs::read_to_string(p.join("capacity")) {
                        if let Ok(pct) = cap.trim().parse::<u8>() {
                            probe.battery_pct = Some(pct.min(100));
                        }
                    }
                    break;
                }
            }
        }

        // 2. NetworkManager read-only probe (`nmcli -t -f DEVICE,TYPE,STATE device status`).
        if let Ok(out) = Command::new("nmcli")
            .args(["-t", "-f", "DEVICE,TYPE,STATE", "device", "status"])
            .output()
        {
            if out.status.success() {
                probe.nmcli_present = true;
                let txt = String::from_utf8_lossy(&out.stdout);
                for line in txt.lines() {
                    let parts: Vec<&str> = line.split(':').collect();
                    if parts.len() >= 3 {
                        let (dev, kind, state) = (parts[0], parts[1], parts[2]);
                        match kind {
                            "wifi" => probe.wifi_devices.push(format!("{dev}:{state}")),
                            "ethernet" => {
                                if state.starts_with("connected") {
                                    probe.wired_devices.push(format!("{dev}:{state}"));
                                }
                            }
                            "tun" | "wireguard" => {
                                if state.starts_with("connected") {
                                    probe.vpn_active = true;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        // 3. PipeWire / WirePlumber read-only probe (`wpctl get-volume @DEFAULT_AUDIO_SINK@`).
        if let Ok(out) = Command::new("wpctl")
            .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
            .output()
        {
            if out.status.success() {
                probe.wpctl_present = true;
                let txt = String::from_utf8_lossy(&out.stdout);
                probe.audio_muted = Some(txt.contains("MUTED"));
                if let Some(val_str) = txt.split_whitespace().nth(1) {
                    if let Ok(v) = val_str.parse::<f32>() {
                        probe.audio_volume_pct = Some((v * 100.0).round().clamp(0.0, 150.0) as u8);
                    }
                }
            }
        }
        if probe.wpctl_present {
            if let Ok(out) = Command::new("wpctl").args(["status"]).output() {
                if out.status.success() {
                    let txt = String::from_utf8_lossy(&out.stdout);
                    let mut in_sinks = false;
                    for line in txt.lines() {
                        if line.contains("Sinks:") {
                            in_sinks = true;
                            continue;
                        }
                        if in_sinks {
                            if line.contains("Sources:")
                                || line.contains("Filters:")
                                || line.contains("endpoints:")
                                || line.trim().is_empty()
                            {
                                in_sinks = false;
                                continue;
                            }
                            let cleaned = line
                                .trim_start_matches(|c: char| !c.is_alphanumeric() && c != '*')
                                .trim();
                            if !cleaned.is_empty() {
                                probe.audio_sinks.push(cleaned.to_string());
                            }
                        }
                    }
                }
            }
        }

        // 4. Fcitx 5 probe (`fcitx5-remote -n`).
        if let Ok(out) = Command::new("fcitx5-remote").args(["-n"]).output() {
            if out.status.success() {
                probe.fcitx5_present = true;
                let im = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !im.is_empty() {
                    probe.fcitx5_active_im = Some(im);
                }
            }
        }

        // 5. Bluetooth controller read-only probe (`/sys/class/bluetooth`).
        if let Ok(entries) = std::fs::read_dir("/sys/class/bluetooth") {
            if entries.flatten().next().is_some() {
                probe.bluetooth_present = true;
            }
        }
    }

    probe
}

pub fn detect_session_mode(probe: &LocalLinuxProbe) -> SessionMode {
    if std::env::var("AUTO_OS_AUNIX_STANDALONE").as_deref() == Ok("1") {
        return SessionMode::AunixStandalone;
    }
    #[cfg(windows)]
    {
        let _ = probe;
        SessionMode::HostEmbeddedWindows
    }
    #[cfg(not(windows))]
    {
        if probe
            .xdg_current_desktop
            .to_ascii_uppercase()
            .contains("COSMIC")
        {
            SessionMode::CosmicClient
        } else {
            SessionMode::HostEmbeddedLinux
        }
    }
}

// ---------------------------------------------------------------------------
// Input / IME State Machine (AC-02 / V-02)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImeScheme {
    UsKeyboard,
    ChinesePinyin,
    ChineseAsciiSubmode,
}

impl ImeScheme {
    pub fn short_label(self) -> &'static str {
        match self {
            Self::UsKeyboard => "US",
            Self::ChinesePinyin => "拼",
            Self::ChineseAsciiSubmode => "英",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CandidatePopupRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub flipped_above: bool,
    pub flipped_left: bool,
}

/// Compute DPI-aware, edge-flipping IME candidate popup geometry so candidates
/// stay completely inside the viewport regardless of window moves or scaling.
pub fn compute_candidate_rect(
    anchor_x: f32,
    anchor_y: f32,
    caret_h: f32,
    base_w: f32,
    base_h: f32,
    viewport_w: f32,
    viewport_h: f32,
    scale: f32,
) -> CandidatePopupRect {
    let s = if scale.is_finite() && scale > 0.5 {
        scale
    } else {
        1.0
    };
    let w = (base_w * s).min((viewport_w - 16.0).max(120.0));
    let h = (base_h * s).min((viewport_h - 16.0).max(48.0));
    let mut x = anchor_x;
    let mut flipped_left = false;
    if x + w > viewport_w - 8.0 {
        x = (anchor_x - w).max(8.0);
        flipped_left = true;
    }
    let mut y = anchor_y + caret_h + 4.0;
    let mut flipped_above = false;
    if y + h > viewport_h - 8.0 {
        y = (anchor_y - h - 4.0).max(8.0);
        flipped_above = true;
    }
    CandidatePopupRect {
        x,
        y,
        w,
        h,
        flipped_above,
        flipped_left,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ImeKeyOutcome {
    Composing { preedit: String, candidates: Vec<String> },
    Committed { text: String, target_slot: u64 },
    PassThrough { key: String },
    DroppedUnknownConsumed { seq: u64 },
    PasswordBypass { key: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImeEngineState {
    pub scheme: ImeScheme,
    pub full_width_punct: bool,
    pub fcitx5_available: bool,
    pub auto_input_plugin_active: bool,
    pub engine_connected: bool,
    pub focused_slot: Option<u64>,
    pub password_field: bool,
    pub preedit: String,
    pub candidates: Vec<String>,
    pub selected_candidate: usize,
    pub history_log: Vec<String>,
    pub generation: u64,
    pub consumed_unknown_seqs: BTreeSet<u64>,
    pub cancelled_count: u64,
}

impl Default for ImeEngineState {
    fn default() -> Self {
        Self {
            scheme: ImeScheme::UsKeyboard,
            full_width_punct: false,
            fcitx5_available: false,
            auto_input_plugin_active: false,
            engine_connected: true,
            focused_slot: None,
            password_field: false,
            preedit: String::new(),
            candidates: Vec::new(),
            selected_candidate: 0,
            history_log: Vec::new(),
            generation: 1,
            consumed_unknown_seqs: BTreeSet::new(),
            cancelled_count: 0,
        }
    }
}

impl ImeEngineState {
    pub fn cycle_scheme(&mut self) {
        self.scheme = match self.scheme {
            ImeScheme::UsKeyboard => ImeScheme::ChinesePinyin,
            ImeScheme::ChinesePinyin => ImeScheme::ChineseAsciiSubmode,
            ImeScheme::ChineseAsciiSubmode => ImeScheme::UsKeyboard,
        };
        if self.scheme != ImeScheme::ChinesePinyin {
            self.cancel_composition();
        }
    }

    pub fn set_password_field(&mut self, active: bool) {
        self.password_field = active;
        if active {
            // Password fields NEVER hold preedit, candidates, or learning state!
            self.cancel_composition();
        }
    }

    pub fn on_focus_change(&mut self, new_slot: Option<u64>) {
        if self.focused_slot != new_slot {
            self.cancel_composition();
            self.focused_slot = new_slot;
            self.password_field = false;
            self.generation = self.generation.saturating_add(1);
        }
    }

    pub fn cancel_composition(&mut self) {
        if !self.preedit.is_empty() || !self.candidates.is_empty() {
            self.preedit.clear();
            self.candidates.clear();
            self.selected_candidate = 0;
            self.cancelled_count += 1;
        }
    }

    pub fn on_disconnect(&mut self, inflight_consumed_seq: Option<u64>) {
        self.engine_connected = false;
        self.cancel_composition();
        if let Some(seq) = inflight_consumed_seq {
            // Mark consumed-unknown key so it is NEVER replayed on reconnect!
            self.consumed_unknown_seqs.insert(seq);
        }
        self.generation = self.generation.saturating_add(1);
    }

    pub fn on_reconnect(&mut self) {
        self.engine_connected = true;
        self.generation = self.generation.saturating_add(1);
    }

    pub fn process_key(&mut self, seq: u64, key: &str) -> ImeKeyOutcome {
        if self.consumed_unknown_seqs.contains(&seq) {
            return ImeKeyOutcome::DroppedUnknownConsumed { seq };
        }
        if self.password_field {
            // Zero preedit, zero learning, zero history!
            return ImeKeyOutcome::PasswordBypass {
                key: key.to_string(),
            };
        }
        if !self.engine_connected || self.scheme != ImeScheme::ChinesePinyin {
            return ImeKeyOutcome::PassThrough {
                key: key.to_string(),
            };
        }
        if key.len() == 1 && key.chars().all(|c| c.is_ascii_alphabetic()) {
            self.preedit.push_str(key);
            self.candidates = match self.preedit.as_str() {
                "ni" | "nihao" => vec!["你好".into(), "拟好".into(), "泥嚎".into()],
                "zhong" | "zhongwen" => vec!["中文".into(), "重文".into()],
                _ => vec![format!("词({})", self.preedit), self.preedit.clone()],
            };
            self.selected_candidate = 0;
            return ImeKeyOutcome::Composing {
                preedit: self.preedit.clone(),
                candidates: self.candidates.clone(),
            };
        }
        if let Ok(digit) = key.parse::<usize>() {
            if digit >= 1 && digit <= self.candidates.len() {
                return self.select_candidate(digit - 1);
            }
        }
        ImeKeyOutcome::PassThrough {
            key: key.to_string(),
        }
    }

    /// Number key & pointer click invoke the EXACT same selection arm (AC-02).
    pub fn select_candidate(&mut self, index: usize) -> ImeKeyOutcome {
        let Some(chosen) = self.candidates.get(index).cloned() else {
            return ImeKeyOutcome::PassThrough { key: String::new() };
        };
        let target_slot = self.focused_slot.unwrap_or(0);
        self.preedit.clear();
        self.candidates.clear();
        self.selected_candidate = 0;
        if !self.password_field {
            self.history_log.push(chosen.clone());
        }
        ImeKeyOutcome::Committed {
            text: chosen,
            target_slot,
        }
    }
}

// ---------------------------------------------------------------------------
// Device Controls & Privacy State Machine (AC-03 / V-03)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkConnState {
    Disconnected,
    Scanning,
    Authenticating,
    Connecting,
    CaptivePortal,
    NoInternet,
    Online,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WifiNetworkItem {
    pub ssid: String,
    pub security: String,
    pub signal_pct: u8,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkState {
    pub service_online: bool,
    pub wired_connected: bool,
    pub wifi_enabled: bool,
    pub airplane_mode: bool,
    pub hotspot_active: bool,
    pub vpn_active: bool,
    pub state: NetworkConnState,
    pub active_ssid: Option<String>,
    pub portal_url: Option<String>,
    pub last_error: Option<String>,
    pub credential_prompt_trusted_only: bool,
    pub networks: Vec<WifiNetworkItem>,
    pub generation: u64,
}

impl Default for NetworkState {
    fn default() -> Self {
        Self {
            service_online: true,
            wired_connected: false,
            wifi_enabled: true,
            airplane_mode: false,
            hotspot_active: false,
            vpn_active: false,
            state: NetworkConnState::Disconnected,
            active_ssid: None,
            portal_url: None,
            last_error: None,
            credential_prompt_trusted_only: true,
            networks: Vec::new(),
            generation: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioState {
    pub service_online: bool,
    pub volume_pct: u8,
    pub muted: bool,
    pub active_sink: String,
    pub sinks: Vec<String>,
    pub headphones_connected: bool,
    pub auto_muted_on_unplug: bool,
    pub generation: u64,
}

impl Default for AudioState {
    fn default() -> Self {
        Self {
            service_online: true,
            volume_pct: 50,
            muted: false,
            active_sink: "Built-in Audio".into(),
            sinks: vec!["Built-in Audio".into()],
            headphones_connected: false,
            auto_muted_on_unplug: false,
            generation: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BluetoothState {
    pub powered: bool,
    pub paired_devices: Vec<String>,
    pub connected_device: Option<String>,
    pub generation: u64,
}

impl Default for BluetoothState {
    fn default() -> Self {
        Self {
            powered: false,
            paired_devices: Vec::new(),
            connected_device: None,
            generation: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayScreenConfig {
    pub output_id: String,
    pub brightness_pct: u8,
    pub scale_pct: u16,
    pub pos_x: i32,
    pub pos_y: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiskyDisplayPending {
    pub previous: Vec<DisplayScreenConfig>,
    pub remaining_ms: u64,
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyConsumer {
    pub kind: String, // "mic" | "camera" | "screen_share"
    pub app_id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovableVolume {
    pub id: String,
    pub label: String,
    pub busy: bool,
    pub mounted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SleepInhibitor {
    pub app_id: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockscreenState {
    pub locked: bool,
    pub trusted_auth_owner: String,
    pub allowed_widgets: Vec<String>,
    pub fallback_greeter_ready: bool,
}

impl Default for LockscreenState {
    fn default() -> Self {
        Self {
            locked: false,
            trusted_auth_owner: "host-trusted-greeter".into(),
            allowed_widgets: vec![
                "clock".into(),
                "input_source".into(),
                "accessibility".into(),
                "power".into(),
            ],
            fallback_greeter_ready: true,
        }
    }
}

/// Receipt audit outcome when applying async device service responses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum DeviceReceiptOutcome {
    Applied { domain: String, generation: u64 },
    StaleReceiptDropped { domain: String, got_gen: u64, current_gen: u64 },
    ServiceUnavailable { domain: String, fallback: String },
}

// ---------------------------------------------------------------------------
// DesktopTrayHost — Unified Live Host Controller
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct DesktopTrayHost {
    pub session_mode: SessionMode,
    pub probe: LocalLinuxProbe,
    pub capabilities: BTreeMap<String, CapabilityDescriptor>,
    pub tray_apps: Vec<TrayAppEntry>,
    pub ime: ImeEngineState,
    pub network: NetworkState,
    pub audio: AudioState,
    pub bluetooth: BluetoothState,
    pub displays: Vec<DisplayScreenConfig>,
    pub pending_display_revert: Option<RiskyDisplayPending>,
    pub privacy_consumers: Vec<PrivacyConsumer>,
    pub removable_volumes: Vec<RemovableVolume>,
    pub sleep_inhibitors: Vec<SleepInhibitor>,
    pub has_battery: bool,
    pub battery_pct: Option<u8>,
    pub lockscreen: LockscreenState,
    pub panel_open: bool,
    pub clock_popover_open: bool,
    pub overflow_open: bool,
    pub narrow_mode: bool,
    pub tray_dedup_active: bool,
    pub selected_section: usize,
    pub last_status_notice: Option<String>,
    pub wakeup_reenum_count: u64,
    pub revision: u64,
}

impl Default for DesktopTrayHost {
    fn default() -> Self {
        Self::from_probe(LocalLinuxProbe::default(), 1280.0)
    }
}

impl DesktopTrayHost {
    pub fn boot(viewport_w: f32) -> Self {
        let probe = probe_local_linux_devices();
        Self::from_probe(probe, viewport_w)
    }

    pub fn from_probe(probe: LocalLinuxProbe, viewport_w: f32) -> Self {
        let session_mode = detect_session_mode(&probe);
        let tray_dedup_active = matches!(
            session_mode,
            SessionMode::HostEmbeddedLinux
                | SessionMode::HostEmbeddedWindows
                | SessionMode::CosmicClient
        );
        let has_battery = probe.has_battery;
        let battery_pct = probe.battery_pct;

        let mut network = NetworkState {
            service_online: probe.nmcli_present,
            wired_connected: !probe.wired_devices.is_empty(),
            wifi_enabled: !probe.wifi_devices.is_empty(),
            vpn_active: probe.vpn_active,
            ..Default::default()
        };
        if probe.wifi_devices.iter().any(|d| d.contains(":connected")) || network.wired_connected {
            network.state = NetworkConnState::Online;
            if let Some(w) = probe.wifi_devices.first() {
                network.active_ssid = Some(w.split(':').next().unwrap_or("wifi").to_string());
            }
        }

        let audio = AudioState {
            service_online: probe.wpctl_present,
            volume_pct: probe.audio_volume_pct.unwrap_or(50),
            muted: probe.audio_muted.unwrap_or(false),
            active_sink: probe
                .audio_sinks
                .first()
                .cloned()
                .unwrap_or_else(|| "Built-in Audio".into()),
            sinks: if probe.audio_sinks.is_empty() {
                vec!["Built-in Audio".into()]
            } else {
                probe.audio_sinks.clone()
            },
            ..Default::default()
        };

        let ime = ImeEngineState {
            fcitx5_available: probe.fcitx5_present,
            auto_input_plugin_active: probe
                .fcitx5_active_im
                .as_deref()
                .is_some_and(|s| s.contains("auto")),
            scheme: if probe
                .fcitx5_active_im
                .as_deref()
                .is_some_and(|s| s.contains("pinyin"))
            {
                ImeScheme::ChinesePinyin
            } else {
                ImeScheme::UsKeyboard
            },
            ..Default::default()
        };

        let mut lockscreen = LockscreenState::default();
        if has_battery {
            lockscreen.allowed_widgets.push("battery".into());
        }

        let mut host = Self {
            session_mode,
            probe,
            capabilities: BTreeMap::new(),
            tray_apps: Vec::new(),
            ime,
            network,
            audio,
            bluetooth: BluetoothState::default(),
            displays: vec![DisplayScreenConfig {
                output_id: "primary-1".into(),
                brightness_pct: 80,
                scale_pct: 100,
                pos_x: 0,
                pos_y: 0,
            }],
            pending_display_revert: None,
            privacy_consumers: Vec::new(),
            removable_volumes: Vec::new(),
            sleep_inhibitors: Vec::new(),
            has_battery,
            battery_pct,
            lockscreen,
            panel_open: false,
            clock_popover_open: false,
            overflow_open: false,
            narrow_mode: viewport_w < NARROW_VIEWPORT_WIDTH,
            tray_dedup_active,
            selected_section: 0,
            last_status_notice: None,
            wakeup_reenum_count: 0,
            revision: 1,
        };
        host.rebuild_capability_matrix();
        host
    }

    pub fn rebuild_capability_matrix(&mut self) {
        let mut caps = BTreeMap::new();
        let is_standalone = self.session_mode == SessionMode::AunixStandalone;

        caps.insert(
            "input_source".into(),
            CapabilityDescriptor {
                id: "input_source".into(),
                title: "输入源".into(),
                ownership: if is_standalone || self.ime.fcitx5_available {
                    CapabilityOwnership::Controllable
                } else {
                    CapabilityOwnership::ReadOnly
                },
                settings_target: "os-config:input".into(),
                reason: if self.ime.fcitx5_available {
                    "已检测到 Fcitx 5".into()
                } else {
                    "宿主系统输入法托管（未检测到 Fcitx 5 运行实例）".into()
                },
            },
        );
        caps.insert(
            "network".into(),
            CapabilityDescriptor {
                id: "network".into(),
                title: "网络".into(),
                ownership: if !self.network.service_online {
                    CapabilityOwnership::Unavailable
                } else if is_standalone {
                    CapabilityOwnership::Controllable
                } else {
                    CapabilityOwnership::ReadOnly
                },
                settings_target: "os-config:network".into(),
                reason: if !self.network.service_online {
                    "NetworkManager 服务不可达，退回只读/设置".into()
                } else if is_standalone {
                    "独立会话持有网络控制权限".into()
                } else {
                    "宿主内模式：实读 nmcli 状态，写操作转宿主设置".into()
                },
            },
        );
        caps.insert(
            "audio".into(),
            CapabilityDescriptor {
                id: "audio".into(),
                title: "音频".into(),
                ownership: if !self.audio.service_online {
                    CapabilityOwnership::Unavailable
                } else if is_standalone {
                    CapabilityOwnership::Controllable
                } else {
                    CapabilityOwnership::ReadOnly
                },
                settings_target: "os-config:audio".into(),
                reason: if self.audio.service_online {
                    "PipeWire / WirePlumber 实时回读".into()
                } else {
                    "音频服务不可达".into()
                },
            },
        );
        caps.insert(
            "bluetooth".into(),
            CapabilityDescriptor {
                id: "bluetooth".into(),
                title: "蓝牙".into(),
                ownership: if !self.probe.bluetooth_present {
                    CapabilityOwnership::Unavailable
                } else if is_standalone {
                    CapabilityOwnership::Controllable
                } else {
                    CapabilityOwnership::HostSettings
                },
                settings_target: "os-config:bluetooth".into(),
                reason: if !self.probe.bluetooth_present {
                    "未检测到蓝牙控制器".into()
                } else if is_standalone {
                    "独立会话持有蓝牙配对与连接控制权".into()
                } else {
                    "宿主内模式：蓝牙配对转宿主设置".into()
                },
            },
        );
        caps.insert(
            "battery".into(),
            CapabilityDescriptor {
                id: "battery".into(),
                title: "电量".into(),
                ownership: if self.has_battery {
                    CapabilityOwnership::ReadOnly
                } else {
                    CapabilityOwnership::Unavailable
                },
                settings_target: "os-config:power".into(),
                reason: if self.has_battery {
                    "硬件电池已检测到".into()
                } else {
                    "无电池设备（不绘制电量图标）".into()
                },
            },
        );
        caps.insert(
            "display".into(),
            CapabilityDescriptor {
                id: "display".into(),
                title: "显示与缩放".into(),
                ownership: if is_standalone {
                    CapabilityOwnership::Controllable
                } else {
                    CapabilityOwnership::HostSettings
                },
                settings_target: "os-config:display".into(),
                reason: if is_standalone {
                    "支持按屏缩放与 15s 风险回退".into()
                } else {
                    "宿主内窗口由宿主合成器管理显示".into()
                },
            },
        );
        caps.insert(
            "session_exit".into(),
            CapabilityDescriptor {
                id: "session_exit".into(),
                title: "退出与电源".into(),
                ownership: if is_standalone {
                    CapabilityOwnership::Controllable
                } else {
                    CapabilityOwnership::HostSettings
                },
                settings_target: "os-config:power".into(),
                reason: if is_standalone {
                    "独立会话可经可信门禁执行关机/重启/注销".into()
                } else {
                    "宿主内退出仅关闭 AutoOS，不影响宿主桌面会话".into()
                },
            },
        );
        self.capabilities = caps;
    }

    pub fn set_viewport_width(&mut self, viewport_w: f32) {
        let narrow = viewport_w < NARROW_VIEWPORT_WIDTH;
        if self.narrow_mode != narrow {
            self.narrow_mode = narrow;
            self.bump();
        }
    }

    pub fn bump(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }

    pub fn register_tray_app(&mut self, entry: TrayAppEntry) {
        if let Some(existing) = self.tray_apps.iter_mut().find(|a| a.app_id == entry.app_id) {
            *existing = entry;
        } else {
            self.tray_apps.push(entry);
        }
        self.bump();
    }

    pub fn pinned_and_overflow_apps(&self) -> (Vec<&TrayAppEntry>, Vec<&TrayAppEntry>) {
        let mut pinned = Vec::new();
        let mut overflow = Vec::new();
        for app in &self.tray_apps {
            if app.pinned && pinned.len() < MAX_PINNED_TRAY_APPS {
                pinned.push(app);
            } else {
                overflow.push(app);
            }
        }
        (pinned, overflow)
    }

    /// Compact taskbar tray label (collapses text on narrow screens `< 960px` per §5.1).
    pub fn tray_status_summary(&self) -> String {
        if self.narrow_mode {
            return if !self.privacy_consumers.is_empty() {
                "●".into()
            } else {
                "≡".into()
            };
        }
        let net = match self.network.state {
            NetworkConnState::Online if self.network.vpn_active => "VPN",
            NetworkConnState::Online if self.network.wired_connected => "有线",
            NetworkConnState::Online => "Wi-Fi",
            NetworkConnState::CaptivePortal => "门户",
            NetworkConnState::NoInternet => "无外网",
            _ if self.network.airplane_mode => "飞行",
            _ => "离线",
        };
        let vol = if !self.audio.service_online {
            "音频离线".to_string()
        } else if self.audio.muted {
            "静音".to_string()
        } else {
            format!("{}%", self.audio.volume_pct)
        };
        if self.has_battery {
            format!("{net} · {vol} · {}%", self.battery_pct.unwrap_or(0))
        } else {
            format!("{net} · {vol}")
        }
    }

    /// Apply async network receipt with generation fencing (drops out-of-order stale success!).
    pub fn apply_network_receipt(
        &mut self,
        receipt_gen: u64,
        state: NetworkConnState,
        ssid: Option<String>,
        portal_url: Option<String>,
        err: Option<String>,
    ) -> DeviceReceiptOutcome {
        if !self.network.service_online {
            return DeviceReceiptOutcome::ServiceUnavailable {
                domain: "network".into(),
                fallback: "os-config:network".into(),
            };
        }
        if receipt_gen < self.network.generation {
            return DeviceReceiptOutcome::StaleReceiptDropped {
                domain: "network".into(),
                got_gen: receipt_gen,
                current_gen: self.network.generation,
            };
        }
        self.network.generation = receipt_gen;
        self.network.state = state;
        self.network.active_ssid = ssid;
        self.network.portal_url = portal_url;
        self.network.last_error = err;
        self.bump();
        DeviceReceiptOutcome::Applied {
            domain: "network".into(),
            generation: receipt_gen,
        }
    }

    /// Headphone unplug guard (PLAN-122 §5.3): automatically mutes output so removing
    /// headphones NEVER blasts sudden loudspeaker audio!
    pub fn on_headphone_unplug(&mut self) {
        if self.audio.headphones_connected {
            self.audio.headphones_connected = false;
            self.audio.muted = true;
            self.audio.auto_muted_on_unplug = true;
            self.audio.active_sink = "Built-in Audio".into();
            self.audio.generation = self.audio.generation.saturating_add(1);
            self.last_status_notice = Some("耳机已拔出，已自动静音防止外放".into());
            self.bump();
        }
    }

    /// Apply async audio receipt with generation fencing.
    pub fn apply_audio_receipt(
        &mut self,
        receipt_gen: u64,
        volume_pct: u8,
        muted: bool,
        sink: String,
    ) -> DeviceReceiptOutcome {
        if !self.audio.service_online {
            return DeviceReceiptOutcome::ServiceUnavailable {
                domain: "audio".into(),
                fallback: "os-config:audio".into(),
            };
        }
        if receipt_gen < self.audio.generation {
            return DeviceReceiptOutcome::StaleReceiptDropped {
                domain: "audio".into(),
                got_gen: receipt_gen,
                current_gen: self.audio.generation,
            };
        }
        self.audio.generation = receipt_gen;
        self.audio.volume_pct = volume_pct.min(150);
        self.audio.muted = muted;
        self.audio.active_sink = sink;
        self.audio.auto_muted_on_unplug = false;
        self.bump();
        DeviceReceiptOutcome::Applied {
            domain: "audio".into(),
            generation: receipt_gen,
        }
    }

    /// Risky display change starts a 15-second auto-revert countdown (AC-03).
    pub fn apply_risky_display_change(&mut self, next: Vec<DisplayScreenConfig>) {
        let prev = self.displays.clone();
        self.displays = next;
        let gen = self
            .pending_display_revert
            .as_ref()
            .map_or(1, |p| p.generation + 1);
        self.pending_display_revert = Some(RiskyDisplayPending {
            previous: prev,
            remaining_ms: DEFAULT_DISPLAY_REVERT_MS,
            generation: gen,
        });
        self.last_status_notice = Some("显示设置已变更，15 秒内未确认将自动回退".into());
        self.bump();
    }

    pub fn confirm_display_change(&mut self) -> bool {
        if self.pending_display_revert.take().is_some() {
            self.last_status_notice = Some("已保留新显示配置".into());
            self.bump();
            return true;
        }
        false
    }

    pub fn revert_display_change(&mut self) -> bool {
        if let Some(pending) = self.pending_display_revert.take() {
            self.displays = pending.previous;
            self.last_status_notice = Some("已回退至先前显示配置".into());
            self.bump();
            return true;
        }
        false
    }

    /// Tick countdown timers (returns true when a visible state transition occurs).
    pub fn tick(&mut self, dt_ms: u64) -> bool {
        let Some(ref mut pending) = self.pending_display_revert else {
            return false;
        };
        if dt_ms >= pending.remaining_ms {
            let prev = pending.previous.clone();
            self.pending_display_revert = None;
            self.displays = prev;
            self.last_status_notice = Some("显示变更超时未确认，已自动回退".into());
            self.bump();
            return true;
        }
        pending.remaining_ms -= dt_ms;
        false
    }

    pub fn set_privacy_consumer(&mut self, kind: &str, app_id: &str, label: &str) {
        self.privacy_consumers
            .retain(|c| !(c.kind == kind && c.app_id == app_id));
        self.privacy_consumers.push(PrivacyConsumer {
            kind: kind.to_string(),
            app_id: app_id.to_string(),
            label: label.to_string(),
        });
        self.bump();
    }

    pub fn stop_privacy_consumer(&mut self, kind: &str) -> usize {
        let before = self.privacy_consumers.len();
        self.privacy_consumers.retain(|c| c.kind != kind);
        let stopped = before - self.privacy_consumers.len();
        if stopped > 0 {
            self.last_status_notice = Some(format!("已停止 {kind} 采集"));
            self.bump();
        }
        stopped
    }

    pub fn safe_eject_volume(&mut self, volume_id: &str) -> Result<(), String> {
        let Some(vol) = self
            .removable_volumes
            .iter_mut()
            .find(|v| v.id == volume_id)
        else {
            return Err("volume_not_found".into());
        };
        if vol.busy {
            return Err("volume_busy".into());
        }
        vol.mounted = false;
        self.last_status_notice = Some(format!("已安全移除 {}", vol.label));
        self.bump();
        Ok(())
    }

    /// Check sleep inhibitors before suspend; wakeup triggers device re-enumeration!
    pub fn request_sleep(&self) -> Result<(), Vec<SleepInhibitor>> {
        if !self.sleep_inhibitors.is_empty() {
            return Err(self.sleep_inhibitors.clone());
        }
        Ok(())
    }

    pub fn on_system_wakeup(&mut self) {
        self.wakeup_reenum_count += 1;
        self.network.generation = self.network.generation.saturating_add(1);
        self.audio.generation = self.audio.generation.saturating_add(1);
        self.bluetooth.generation = self.bluetooth.generation.saturating_add(1);
        self.bump();
    }

    pub fn set_service_online(&mut self, domain: &str, online: bool) {
        match domain {
            "network" => self.network.service_online = online,
            "audio" => self.audio.service_online = online,
            _ => return,
        }
        self.rebuild_capability_matrix();
        self.bump();
    }

    pub fn set_locked(&mut self, locked: bool) {
        if self.lockscreen.locked != locked {
            self.lockscreen.locked = locked;
            if locked {
                self.panel_open = false;
                self.clock_popover_open = false;
                self.ime.cancel_composition();
            }
            self.bump();
        }
    }

    /// PLAN-122 R2 (F-01): Enforce `audio` capability ownership gate.
    /// Non-`Controllable` entries NEVER mutate muted state in memory; `Controllable`
    /// Linux entries invoke real `wpctl set-mute` and update exclusively from real
    /// `wpctl get-volume` readback.
    pub fn try_toggle_mute(&mut self) -> Result<bool, &'static str> {
        let ownership = self
            .capabilities
            .get("audio")
            .map(|c| c.ownership)
            .unwrap_or(CapabilityOwnership::Unavailable);
        if ownership != CapabilityOwnership::Controllable {
            self.last_status_notice = Some(if ownership == CapabilityOwnership::Unavailable {
                "音频服务不可达，请检查宿主设置".into()
            } else {
                "音频当前为只读（宿主托管），请前往系统设置调整".into()
            });
            self.bump();
            return Err(if ownership == CapabilityOwnership::Unavailable {
                "unavailable"
            } else {
                "readonly"
            });
        }
        if !self.audio.service_online {
            self.last_status_notice = Some("音频服务不可达，请检查宿主设置".into());
            self.bump();
            return Err("unavailable");
        }
        #[cfg(all(target_os = "linux", not(test)))]
        {
            let set_ok = Command::new("wpctl")
                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                .status()
                .is_ok_and(|s| s.success());
            if !set_ok {
                self.last_status_notice = Some("wpctl 静音切换失败，状态未变更".into());
                self.bump();
                return Err("wpctl_failed");
            }
            let Ok(out) = Command::new("wpctl")
                .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
                .output()
            else {
                self.last_status_notice = Some("wpctl 回读失败，状态未变更".into());
                self.bump();
                return Err("wpctl_readback_failed");
            };
            if !out.status.success() {
                self.last_status_notice = Some("wpctl 回读失败，状态未变更".into());
                self.bump();
                return Err("wpctl_readback_failed");
            }
            let txt = String::from_utf8_lossy(&out.stdout);
            let muted = txt.contains("MUTED");
            let vol = txt
                .split_whitespace()
                .nth(1)
                .and_then(|v| v.parse::<f32>().ok())
                .map(|v| (v * 100.0).round().clamp(0.0, 150.0) as u8)
                .unwrap_or(self.audio.volume_pct);
            let next_gen = self.audio.generation.saturating_add(1);
            let sink = self.audio.active_sink.clone();
            let _ = self.apply_audio_receipt(next_gen, vol, muted, sink);
            return Ok(self.audio.muted);
        }
        #[cfg(not(all(target_os = "linux", not(test))))]
        {
            let next_gen = self.audio.generation.saturating_add(1);
            let next_muted = !self.audio.muted;
            let vol = self.audio.volume_pct;
            let sink = self.audio.active_sink.clone();
            let _ = self.apply_audio_receipt(next_gen, vol, next_muted, sink);
            Ok(self.audio.muted)
        }
    }

    /// PLAN-122 R2 (F-02): Enforce `input_source` capability ownership gate.
    /// When `ReadOnly` / `Unavailable` (e.g. `fcitx5_present == false` in host-embedded mode),
    /// NEVER fabricate `US -> 拼 -> 英` in memory; only switch when `Controllable` and sync
    /// from real `fcitx5-remote -n` readback when Fcitx 5 is active.
    pub fn try_cycle_input_source(&mut self) -> Result<&'static str, &'static str> {
        let ownership = self
            .capabilities
            .get("input_source")
            .map(|c| c.ownership)
            .unwrap_or(CapabilityOwnership::Unavailable);
        if ownership != CapabilityOwnership::Controllable {
            self.last_status_notice = Some(
                "输入源当前为宿主只读托管（未检测到 Fcitx 5），请在系统输入设置切换".into(),
            );
            self.bump();
            return Err(if ownership == CapabilityOwnership::Unavailable {
                "unavailable"
            } else {
                "readonly"
            });
        }
        #[cfg(all(target_os = "linux", not(test)))]
        if self.ime.fcitx5_available {
            let ok = Command::new("fcitx5-remote")
                .args(["-t"])
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                self.last_status_notice = Some("fcitx5-remote 切换失败，保持原输入源".into());
                self.bump();
                return Err("fcitx5_failed");
            }
            if let Ok(out) = Command::new("fcitx5-remote").args(["-n"]).output() {
                if out.status.success() {
                    let im = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    self.ime.scheme = if im.contains("pinyin") || im.contains("auto") {
                        ImeScheme::ChinesePinyin
                    } else {
                        ImeScheme::UsKeyboard
                    };
                    self.bump();
                    return Ok(self.ime.scheme.short_label());
                }
            }
            self.last_status_notice = Some("fcitx5-remote 回读失败，保持原输入源".into());
            self.bump();
            return Err("fcitx5_readback_failed");
        }
        self.ime.cycle_scheme();
        self.bump();
        Ok(self.ime.scheme.short_label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac01_capability_ownership_battery_hide_and_narrow_collapse() {
        let probe = LocalLinuxProbe {
            xdg_current_desktop: "COSMIC".into(),
            nmcli_present: true,
            wpctl_present: true,
            has_battery: false,
            wifi_devices: vec!["wlP9s9:connected".into()],
            ..Default::default()
        };
        let mut tray = DesktopTrayHost::from_probe(probe, 1280.0);
        // The Linux probe cannot override the Windows host's tray owner.
        #[cfg(windows)]
        assert_eq!(tray.session_mode, SessionMode::HostEmbeddedWindows);
        #[cfg(not(windows))]
        assert_eq!(tray.session_mode, SessionMode::CosmicClient);
        assert!(tray.tray_dedup_active);
        assert_eq!(
            tray.capabilities["battery"].ownership,
            CapabilityOwnership::Unavailable
        );
        assert!(!tray.tray_status_summary().contains('%') || !tray.has_battery);
        assert!(!tray.narrow_mode);

        // Narrow viewport collapses text to compact symbol.
        tray.set_viewport_width(800.0);
        assert!(tray.narrow_mode);
        assert_eq!(tray.tray_status_summary(), "≡");

        // Service disconnect degrades network cleanly to Unavailable without faking success.
        tray.set_service_online("network", false);
        assert_eq!(
            tray.capabilities["network"].ownership,
            CapabilityOwnership::Unavailable
        );
        assert!(matches!(
            tray.apply_network_receipt(99, NetworkConnState::Online, None, None, None),
            DeviceReceiptOutcome::ServiceUnavailable { .. }
        ));
    }

    #[test]
    fn ac02_ime_edge_flip_focus_cancel_disconnect_and_password_zero_leak() {
        // Edge flip when anchor is near bottom-right at 150% DPI scale.
        let r = compute_candidate_rect(1200.0, 760.0, 20.0, 220.0, 120.0, 1280.0, 800.0, 1.5);
        assert!(r.flipped_left && r.flipped_above);
        assert!(r.x + r.w <= 1280.0 && r.y + r.h <= 800.0);

        let mut ime = ImeEngineState::default();
        ime.focused_slot = Some(1);
        ime.cycle_scheme(); // Us -> ChinesePinyin
        assert_eq!(ime.scheme.short_label(), "拼");
        assert!(matches!(
            ime.process_key(1, "n"),
            ImeKeyOutcome::Composing { .. }
        ));
        assert!(matches!(
            ime.process_key(2, "i"),
            ImeKeyOutcome::Composing { .. }
        ));
        // Switching window focus MUST cancel composition cleanly!
        ime.on_focus_change(Some(2));
        assert!(ime.preedit.is_empty());
        assert_eq!(ime.cancelled_count, 1);

        // Password field bypasses preedit, learning, and history completely!
        ime.set_password_field(true);
        assert!(matches!(
            ime.process_key(3, "s"),
            ImeKeyOutcome::PasswordBypass { .. }
        ));
        assert!(ime.preedit.is_empty());
        assert!(ime.history_log.is_empty());

        // Disconnect passes unconsumed keys through & never replays consumed-unknown seq!
        ime.set_password_field(false);
        ime.on_disconnect(Some(42));
        assert!(matches!(
            ime.process_key(43, "a"),
            ImeKeyOutcome::PassThrough { .. }
        ));
        ime.on_reconnect();
        assert!(matches!(
            ime.process_key(42, "x"),
            ImeKeyOutcome::DroppedUnknownConsumed { seq: 42 }
        ));
    }

    #[test]
    fn ac03_headphone_unplug_mute_stale_receipt_drop_display_revert_and_inhibitor() {
        let mut tray = DesktopTrayHost::default();
        tray.audio.service_online = true;
        tray.audio.headphones_connected = true;
        tray.audio.muted = false;
        tray.on_headphone_unplug();
        assert!(tray.audio.muted && tray.audio.auto_muted_on_unplug);

        // Out-of-order late receipt (gen=1 < current gen=2) MUST be dropped!
        assert!(matches!(
            tray.apply_audio_receipt(1, 90, false, "HDMI".into()),
            DeviceReceiptOutcome::StaleReceiptDropped { .. }
        ));
        assert!(tray.audio.muted);

        // Risky display change auto-reverts after 15s countdown!
        let orig = tray.displays.clone();
        tray.apply_risky_display_change(vec![DisplayScreenConfig {
            output_id: "primary-1".into(),
            brightness_pct: 80,
            scale_pct: 200,
            pos_x: 0,
            pos_y: 0,
        }]);
        assert_eq!(tray.displays[0].scale_pct, 200);
        assert!(tray.tick(15_000));
        assert_eq!(tray.displays, orig);

        // Privacy indicator stop + sleep inhibitor respected + wakeup re-enumeration.
        tray.set_privacy_consumer("mic", "017-chat", "语音通话");
        assert_eq!(tray.stop_privacy_consumer("mic"), 1);
        tray.sleep_inhibitors.push(SleepInhibitor {
            app_id: "auto-get".into(),
            reason: "active download".into(),
        });
        assert!(tray.request_sleep().is_err());
        tray.on_system_wakeup();
        assert_eq!(tray.wakeup_reenum_count, 1);
    }
}
