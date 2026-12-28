//! Workspace state for the compiled Shell. A slot is allocated once per child,
//! never recycled. The owning process and renderer stay alive while off screen.
use super::*;
use crate::ui::shell_projection::SwitcherSnapshot;
use iced::keyboard::{key::Physical, Event as KeyEvent};
use rqhost::LiveInput;

#[cfg(all(target_os = "linux", feature = "linux-x11"))]
#[path = "desktop_x11_keys.rs"]
mod x11_keys;

// A slot lives for one child only. Keep no typed text. CharTyped has no
// matching wire key-up, even if modifiers change while the key is held.
#[derive(Debug, Clone, Copy)]
struct HeldKey {
    seq: u64,
    workspace: usize,
    slot: Option<u64>,
    wire_key: Option<u32>,
}

#[derive(Debug, PartialEq)]
enum ShellKey {
    Consume,
    Dismiss,
    Switcher(ShellEvent),
    Summon,
    Add,
    ToggleDesktop,
    Neighbor { right: bool, moving: bool },
}

#[derive(Debug, PartialEq)]
enum KeyTarget {
    App(u64, LiveInput),
    Shell(ShellKey),
    Drop,
}

#[derive(Debug)]
struct KeyRoute {
    seq: Option<u64>,
    phase: &'static str,
    target: KeyTarget,
}

#[derive(Debug)]
pub(super) struct Workspaces {
    pub(super) current: usize,
    pub(super) count: usize,
    pub(super) show_desktop: bool,
    pub(super) switcher: Option<SwitcherSnapshot>,
    pub(super) chrome_open: bool,
    pub(super) active: bool,
    owner: Option<u64>,
    held: BTreeMap<Physical, HeldKey>,
    key_seq: u64,
    #[cfg(all(target_os = "linux", feature = "linux-x11"))]
    focus_generation: u64,
    #[cfg(all(target_os = "linux", feature = "linux-x11"))]
    last_away_check: Option<std::time::Instant>,
    pending_releases: u8,
    // A composition is for one client only, even if the platform commits
    // after focus moved, or returns to that client before delivering it.
    composing: bool,
    cancelled: bool,
    pub(super) ux04_workspaces: crate::ui::desktop_ux04::WorkspaceRegistry,
    pub(super) transition: crate::ui::desktop_ux04::TransitionState,
    pub(super) swipe: crate::ui::desktop_ux04::SwipeGestureState,
    pub(super) boot_instant: std::time::Instant,
    pub(super) switcher_gens: BTreeMap<u64, u32>,
    pub(super) pending_motion_present: Option<(u64, f64, Option<u64>)>,
    pub(super) pending_key_ready: Option<(u64, f64, Option<u64>)>,
    pub(super) last_tick_ms: Option<f64>,
}

fn resolve_workspaces_store_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("AUTO_DESKTOP_WORKSPACES_FILE") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    if let Ok(p) = std::env::var("AUTO_DESKTOP_LAYOUT_FILE") {
        let pb = PathBuf::from(p.trim());
        if let Some(parent) = pb.parent() {
            return Some(parent.join("desktop-workspaces.json"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return Some(PathBuf::from(home).join(".autoos").join("desktop-workspaces.json"));
        }
    }
    None
}

impl Default for Workspaces {
    fn default() -> Self {
        let ux04_workspaces = crate::ui::desktop_ux04::WorkspaceRegistry::open(
            if cfg!(test) {
                None
            } else {
                resolve_workspaces_store_path()
            },
        );
        Self::from_registry(ux04_workspaces)
    }
}

impl Workspaces {
    /// F-01: Preserve exact persisted non-contiguous workspace IDs (e.g. `[id=3]`
    /// after deleting workspace 1) instead of clamping to `1..=count`.
    pub(super) fn from_registry(
        ux04_workspaces: crate::ui::desktop_ux04::WorkspaceRegistry,
    ) -> Self {
        let count = ux04_workspaces.doc.workspaces.len().max(1);
        let active = ux04_workspaces.doc.active_workspace_id;
        let current = if ux04_workspaces.meta(active).is_some() {
            active
        } else {
            ux04_workspaces
                .doc
                .workspaces
                .first()
                .map_or(1, |w| w.id)
        };
        Self {
            current,
            count,
            show_desktop: false,
            switcher: None,
            chrome_open: false,
            active: true,
            owner: None,
            held: BTreeMap::new(),
            key_seq: 0,
            #[cfg(all(target_os = "linux", feature = "linux-x11"))]
            focus_generation: 0,
            #[cfg(all(target_os = "linux", feature = "linux-x11"))]
            last_away_check: None,
            pending_releases: 0,
            composing: false,
            cancelled: false,
            ux04_workspaces,
            transition: crate::ui::desktop_ux04::TransitionState::default(),
            swipe: crate::ui::desktop_ux04::SwipeGestureState::default(),
            boot_instant: std::time::Instant::now(),
            switcher_gens: BTreeMap::new(),
            pending_motion_present: None,
            pending_key_ready: None,
            last_tick_ms: None,
        }
    }

    pub(super) fn elapsed_ms(&self) -> f64 {
        self.boot_instant.elapsed().as_secs_f64() * 1000.0
    }
    pub(super) fn consume_release(&mut self, button: MouseButton) {
        self.pending_releases |= 1 << button as u8;
    }

    pub(super) fn take_release(&mut self, button: MouseButton) -> bool {
        let flag = 1 << button as u8;
        let consumed = self.pending_releases & flag != 0;
        self.pending_releases &= !flag;
        consumed
    }

    fn cancel_composition(&mut self) {
        self.cancelled |= std::mem::take(&mut self.composing);
    }

    pub(super) fn set_host_focus(
        &mut self,
        active: bool,
        _window: Option<iced::window::Id>,
    ) -> Task<DesktopHostMsg> {
        if self.active == active {
            return Task::none();
        }
        self.active = active;
        if !active {
            // A physical press can survive loss of OS focus, its owner cannot.
            self.cancel_key_owners();
            #[cfg(not(all(target_os = "linux", feature = "linux-x11")))]
            self.held.clear();
        }
        #[cfg(all(target_os = "linux", feature = "linux-x11"))]
        {
            self.focus_generation += 1;
            self.last_away_check = None;
            if active && !self.held.is_empty() {
                if let Some(id) = _window {
                    return self.query_interrupted(id);
                }
            }
        }
        Task::none()
    }

    // A key released outside may already be down *again* by FocusIn. Retire
    // interrupted sequences as soon as we can establish release. Use the
    // existing desktop tick only while cancelled presses remain outstanding.
    #[cfg(all(target_os = "linux", feature = "linux-x11"))]
    pub(super) fn check_away_release(
        &mut self,
        id: Option<iced::window::Id>,
    ) -> Option<Task<DesktopHostMsg>> {
        if self.active || self.held.is_empty() {
            return None;
        }
        let id = id?;
        if self
            .last_away_check
            .is_some_and(|t| t.elapsed() < Duration::from_millis(50))
        {
            return None;
        }
        self.last_away_check = Some(std::time::Instant::now());
        Some(self.query_interrupted(id))
    }

    #[cfg(all(target_os = "linux", feature = "linux-x11"))]
    fn query_interrupted(&self, id: iced::window::Id) -> Task<DesktopHostMsg> {
        let generation = self.focus_generation;
        let interrupted = self.interrupted_keys();
        iced::window::run(id, move |window| {
            let released = x11_keys::released(&interrupted, x11_keys::keymap(window));
            DesktopHostMsg::KeysReleasedAway(generation, released)
        })
    }

    #[cfg(all(target_os = "linux", feature = "linux-x11"))]
    fn interrupted_keys(&self) -> Vec<(Physical, u64)> {
        self.held
            .iter()
            .map(|(&key, held)| (key, held.seq))
            .collect()
    }

    #[cfg(all(target_os = "linux", feature = "linux-x11"))]
    pub(super) fn keys_released_away(&mut self, generation: u64, released: &BTreeSet<u64>) {
        // A late response cannot retire a new press of the same physical key
        // or a still-held key seen during a later focus round trip.
        if generation == self.focus_generation {
            self.held.retain(|_, held| !released.contains(&held.seq));
        }
    }

    // Keep the physical press (including shortcut suppression) until release.
    // A round trip to the old focus must not resurrect a cancelled press.
    fn cancel_key_owners(&mut self) {
        for held in self.held.values_mut() {
            held.slot = None;
        }
    }

    fn shell_key(&self, input: &LiveInput, panel: bool, shared: bool) -> Option<ShellKey> {
        let LiveInput::KeyPressed { key, modifiers } = *input else {
            return panel.then_some(ShellKey::Consume);
        };
        if panel {
            return Some(match (key, self.switcher.is_some()) {
                (27, _) => ShellKey::Dismiss,
                (9, true) if modifiers & 1 != 0 => ShellKey::Switcher(ShellEvent::Back),
                (9 | 39 | 40, true) => ShellKey::Switcher(ShellEvent::Advance),
                (37 | 38, true) => ShellKey::Switcher(ShellEvent::Back),
                (13, true) => ShellKey::Switcher(ShellEvent::Pick),
                _ => ShellKey::Consume,
            });
        }
        if !shared {
            return None;
        }
        match (key, modifiers) {
            (9, 2 | 3) => Some(ShellKey::Summon),
            (78, 6) => Some(ShellKey::Add),
            (68, 6) => Some(ShellKey::ToggleDesktop),
            (37 | 39, 6 | 7) => Some(ShellKey::Neighbor {
                right: key == 39,
                moving: modifiers == 7,
            }),
            _ => None,
        }
    }

    fn route_key(
        &mut self,
        event: &KeyEvent,
        slot: Option<u64>,
        panel: bool,
        shared: bool,
    ) -> Option<KeyRoute> {
        let slot = slot.filter(|_| self.active && !panel);
        let (physical, repeat) = match event {
            KeyEvent::KeyPressed {
                physical_key,
                repeat,
                ..
            } => (*physical_key, *repeat),
            KeyEvent::KeyReleased {
                physical_key,
                modifiers,
                ..
            } => {
                // Resolve the physical press before the stateless converter:
                // Ctrl and Alt may already be up when a shortcut key goes up.
                let held = self.held.remove(physical_key);
                if held.is_none() && rqhost::live_inputs_from_keyboard(event).is_empty() {
                    return None;
                }
                let target = match held {
                    Some(HeldKey {
                        workspace,
                        slot: Some(owner),
                        wire_key: Some(key),
                        ..
                    }) if workspace == self.current && slot == Some(owner) => KeyTarget::App(
                        owner,
                        LiveInput::KeyReleased {
                            key,
                            modifiers: rqhost::wire_modifiers(modifiers),
                        },
                    ),
                    _ => KeyTarget::Drop,
                };
                return Some(KeyRoute {
                    seq: held.map(|h| h.seq),
                    phase: "up",
                    target,
                });
            }
            KeyEvent::ModifiersChanged(_) => return None,
        };
        let input = rqhost::live_inputs_from_keyboard(event).pop()?;
        let wire_key = match input {
            LiveInput::KeyPressed { key, .. } => Some(key),
            _ => None,
        };
        let held = self.held.get(&physical);
        if repeat || held.is_some() {
            // Never reinterpret a held shortcut as text or vice versa. A
            // repeat can only continue an already routed, still-owned press.
            let owner = held
                .filter(|h| h.workspace == self.current && h.wire_key == wire_key)
                .and_then(|h| h.slot)
                .filter(|s| Some(*s) == slot);
            return Some(KeyRoute {
                seq: held.map(|h| h.seq),
                phase: "repeat",
                target: owner.map_or(KeyTarget::Drop, |s| KeyTarget::App(s, input)),
            });
        }

        let target = if !self.active {
            KeyTarget::Drop
        } else if let Some(action) = self.shell_key(&input, panel, shared) {
            KeyTarget::Shell(action)
        } else {
            slot.map_or(KeyTarget::Drop, |s| KeyTarget::App(s, input))
        };
        self.key_seq += 1;
        if self.active {
            self.held.insert(
                physical,
                HeldKey {
                    seq: self.key_seq,
                    workspace: self.current,
                    slot: if matches!(target, KeyTarget::App(..)) {
                        slot
                    } else {
                        None
                    },
                    wire_key,
                },
            );
        }
        Some(KeyRoute {
            seq: Some(self.key_seq),
            phase: "down",
            target,
        })
    }

    pub(super) fn discard_old_ime(&mut self, input: &LiveInput) -> bool {
        match input {
            LiveInput::ImePreedit { text, .. } if !text.is_empty() => {
                self.composing = true;
                self.cancelled = false;
            }
            LiveInput::ImeCommit { .. } | LiveInput::ImeCancelled => {
                self.composing = false;
                return std::mem::take(&mut self.cancelled);
            }
            // Platforms can clear the preedit immediately before commit.
            LiveInput::ImePreedit { .. } => return self.cancelled,
            _ => {}
        }
        false
    }

    pub(super) fn entries(&self) -> Vec<ShellWorkspace> {
        if !self.ux04_workspaces.doc.workspaces.is_empty()
            && self.ux04_workspaces.doc.workspaces.len() == self.count
        {
            return self
                .ux04_workspaces
                .doc
                .workspaces
                .iter()
                .map(|w| ShellWorkspace {
                    id: w.id,
                    name: w.name.clone(),
                    current: w.id == self.current,
                    label: w.id.to_string(),
                    more: String::new(),
                })
                .collect();
        }
        (1..=self.count)
            .map(|id| ShellWorkspace {
                id,
                name: format!("桌面 {id}"),
                current: id == self.current,
                label: id.to_string(),
                more: String::new(),
            })
            .collect()
    }

    fn neighbor(&self, right: bool) -> Option<usize> {
        if !self.ux04_workspaces.doc.workspaces.is_empty()
            && self.ux04_workspaces.doc.workspaces.len() == self.count
        {
            return self.ux04_workspaces.neighbor_id(self.current, right);
        }
        if right {
            self.current.checked_add(1).filter(|n| *n <= self.count)
        } else {
            self.current.checked_sub(1).filter(|n| *n > 0)
        }
    }
}

impl DesktopHostState {
    pub(super) fn has_panel(&self) -> bool {
        self.ws.switcher.is_some()
            || self.desktop_menu()
            || self.picker.is_some()
            || self.ws.chrome_open
            || conn_notes_visible(self)
            || conn_dashboard_visible(self)
            || self.tray.panel_open
            || self.tray.clock_popover_open
            || self.tray.lockscreen.locked
    }

    pub(super) fn reconcile_focus(&mut self) {
        let next = self.focus_slot();
        if next == self.ws.owner {
            return;
        }
        // PLAN-122 (AC-02): Focus change cancels active IME composition cleanly.
        self.tray.ime.on_focus_change(next);
        self.cancel_capture();
        self.ws.cancel_composition();
        self.ws.cancel_key_owners();
        if let Some(c) = self
            .ws
            .owner
            .and_then(|s| self.win(s))
            .and_then(|w| w.client.as_mut())
        {
            c.forward_input(|wid| InputMsg::ImeCancelled { wid });
            c.forward_input(|wid| InputMsg::FilesHoveredLeft { wid });
            c.forward_focus(false);
        }
        self.ws.owner = next;
        if let Some(c) = next
            .and_then(|s| self.win(s))
            .and_then(|w| w.client.as_mut())
        {
            c.forward_focus(true);
        }
    }

    pub(super) fn cancel_capture(&mut self) {
        self.snap_preview = None;
        if let Some(capture) = self.capture.take() {
            let button = match capture {
                Capture::Content(_, button) => button,
                _ => MouseButton::Left,
            };
            self.ws.consume_release(button);
        }
    }

    pub(super) fn add_workspace(&mut self) {
        self.create_workspace_template(crate::ui::desktop_ux04::WorkspaceTemplate::Blank, None);
    }

    pub(super) fn create_workspace_template(
        &mut self,
        template: crate::ui::desktop_ux04::WorkspaceTemplate,
        custom_name: Option<&str>,
    ) {
        if self.opts.native_windows {
            return;
        }
        let id = self
            .ws
            .ux04_workspaces
            .create_workspace(template, custom_name);
        self.ws.count = self.ws.ux04_workspaces.doc.workspaces.len();
        if self.trace_ux {
            eprintln!(
                "[ux-motion] {}",
                serde_json::json!({
                    "action": "workspace_create",
                    "id": id,
                    "count": self.ws.count,
                })
            );
        }
        self.sync_shell_projection(false);
    }

    pub(super) fn rename_workspace(&mut self, id: usize, name: &str) {
        if self.ws.ux04_workspaces.rename(id, name) {
            self.sync_shell_projection(false);
        }
    }

    pub(super) fn set_workspace_icon(&mut self, id: usize, icon: &str) {
        if self.ws.ux04_workspaces.set_icon(id, icon) {
            self.sync_shell_projection(false);
        }
    }

    pub(super) fn reorder_workspace(&mut self, id: usize, new_index: usize) {
        if self.ws.ux04_workspaces.reorder(id, new_index) {
            self.sync_shell_projection(false);
        }
    }

    pub(super) fn duplicate_workspace(&mut self, source_id: usize) {
        if self.opts.native_windows {
            return;
        }
        if self
            .ws
            .ux04_workspaces
            .duplicate_layout_only(source_id)
            .is_some()
        {
            self.ws.count = self.ws.ux04_workspaces.doc.workspaces.len();
            self.sync_shell_projection(false);
        }
    }

    fn sync_active_workspace_context(&mut self) {
        self.grid
            .sync_context(self.ws.current, &self.config.wallpaper_path, self.trace_ux);
        let occ = self.occluding_window_rects();
        self.widgets_host.sync_context(
            self.ws.current,
            self.config.dark_theme,
            &occ,
            &self.grid.metrics,
            self.scale,
            &self.grid,
            self.trace_ux,
        );
        self.push_desktop_surface();
        self.sync_shell_projection(false);
    }

    /// F-01: Safe two-step workspace deletion. Empty workspaces delete immediately;
    /// non-empty workspaces populate `pending_delete` listing target & all windows
    /// until `confirm_delete_workspace()` or `cancel_delete_workspace()`.
    pub(super) fn request_delete_workspace(
        &mut self,
        id: usize,
    ) -> crate::ui::desktop_ux04::DeleteWorkspacePlan {
        if self.opts.native_windows {
            return crate::ui::desktop_ux04::DeleteWorkspacePlan::LastWorkspaceBlocked;
        }
        let slots: Vec<u64> = self
            .spawned
            .iter()
            .filter(|a| a.workspace == id && a.available())
            .filter_map(|a| a.record.slot)
            .collect();
        let plan = self.ws.ux04_workspaces.plan_delete(id, &slots);
        match &plan {
            crate::ui::desktop_ux04::DeleteWorkspacePlan::EmptyImmediate { .. } => {
                self.ws.count = self.ws.ux04_workspaces.doc.workspaces.len();
                self.ws.current = self.ws.ux04_workspaces.doc.active_workspace_id;
                self.sync_active_workspace_context();
            }
            crate::ui::desktop_ux04::DeleteWorkspacePlan::ConfirmMigrate {
                workspace_id,
                target_workspace_id,
                window_slots,
            } => {
                if self.trace_ux {
                    eprintln!(
                        "[ux-motion] {}",
                        serde_json::json!({
                            "action": "workspace_delete_confirm_needed",
                            "ws": workspace_id,
                            "target_ws": target_workspace_id,
                            "window_slots": window_slots,
                        })
                    );
                }
                self.sync_shell_projection(false);
            }
            crate::ui::desktop_ux04::DeleteWorkspacePlan::LastWorkspaceBlocked => {}
        }
        plan
    }

    pub(super) fn cancel_delete_workspace(&mut self) -> bool {
        if self.ws.ux04_workspaces.cancel_delete() {
            self.sync_shell_projection(false);
            true
        } else {
            false
        }
    }

    pub(super) fn confirm_delete_workspace(&mut self) -> bool {
        let Some((_del, target_ws, move_slots)) = self.ws.ux04_workspaces.confirm_delete() else {
            return false;
        };
        for s in move_slots {
            self.move_slot(s, target_ws);
        }
        self.ws.count = self.ws.ux04_workspaces.doc.workspaces.len();
        self.ws.current = self.ws.ux04_workspaces.doc.active_workspace_id;
        self.sync_active_workspace_context();
        true
    }

    /// F-03: Live 3-finger swipe gesture handler driving `SwipeGestureState`.
    pub(super) fn handle_swipe_gesture(&mut self, phase: &str, dx: f32, velocity: f32) {
        let left_ws = self.ws.neighbor(false);
        let right_ws = self.ws.neighbor(true);
        match phase {
            "begin" => self.ws.swipe.begin(self.ws.current),
            "update" => self
                .ws
                .swipe
                .update(dx, velocity, left_ws.is_some(), right_ws.is_some()),
            "end" => {
                match self.ws.swipe.end(self.viewport.width, left_ws, right_ws) {
                    crate::ui::desktop_ux04::SwipeEndOutcome::Committed { target_ws, .. } => {
                        self.select_workspace(target_ws, false);
                    }
                    crate::ui::desktop_ux04::SwipeEndOutcome::Cancelled { .. } => {}
                }
            }
            _ => {}
        }
    }

    pub(super) fn pin_slot_all_workspaces(&mut self, slot: u64, on: bool) {
        if let Some(item) = self
            .spawned
            .iter_mut()
            .find(|a| a.record.slot == Some(slot) && a.available())
        {
            item.all_workspaces = on;
            self.sync_shell_projection(false);
        }
    }

    pub(super) fn select_workspace(&mut self, id: usize, show_desktop: bool) {
        let valid_id = self
            .ws
            .ux04_workspaces
            .doc
            .workspaces
            .iter()
            .any(|w| w.id == id)
            || (1..=self.ws.count).contains(&id);
        if self.opts.native_windows || !valid_id {
            return;
        }
        let t0 = self.ws.elapsed_ms();
        let old_ws = self.ws.current;
        self.cancel_capture();
        self.ws.current = id;
        self.ws.show_desktop = show_desktop;
        self.ws.ux04_workspaces.doc.active_workspace_id = id;
        let _ = self.ws.ux04_workspaces.save();
        let tid = self.ws.transition.start(
            crate::ui::desktop_ux04::TransitionKind::WorkspaceSwitch,
            old_ws,
            id,
            None,
        );
        self.ws.pending_motion_present = Some((tid, t0, None));
        self.ws.pending_key_ready = Some((tid, t0, None));
        self.sync_active_workspace_context();
        let t1 = self.ws.elapsed_ms();
        if self.trace_ux || std::env::var_os("AUTO_OS_RQ_METRICS").is_some() {
            eprintln!(
                "[ux-motion] {}",
                serde_json::json!({
                    "action": "workspace_switch",
                    "tid": tid,
                    "from_ws": old_ws,
                    "to_ws": id,
                    "show_desktop": show_desktop,
                    "duration_ms": self.ws.transition.duration_ms,
                    "reduced_motion": self.ws.transition.reduced_motion,
                    "t_input_ms": t0,
                    "t_compose_ms": t1,
                })
            );
        }
    }

    pub(super) fn move_slot(&mut self, slot: u64, target: usize) {
        let valid_target = self
            .ws
            .ux04_workspaces
            .doc
            .workspaces
            .iter()
            .any(|w| w.id == target)
            || (1..=self.ws.count).contains(&target);
        if self.opts.native_windows || !valid_target {
            return;
        }
        let Some(i) = self
            .spawned
            .iter()
            .position(|a| a.record.slot == Some(slot) && a.workspace != target && a.available())
        else {
            return;
        };
        self.cancel_capture();
        // PLAN-120 §5.3: Cancel active IME composition before moving a window.
        self.ws.cancel_composition();
        if let Some(c) = self.spawned[i]
            .window
            .as_mut()
            .and_then(|w| w.client.as_mut())
        {
            c.forward_input(|wid| InputMsg::ImeCancelled { wid });
        }
        // Global back-to-front order filtered by workspace is its per-desk MRU.
        let mut item = self.spawned.remove(i);
        item.workspace = target;
        self.spawned.push(item);
        self.sync_shell_projection(false);
    }

    fn switcher_event(&mut self, event: ShellEvent) {
        let Some(snap) = self.ws.switcher.as_mut() else {
            return;
        };
        snap.events = vec![event];
        let mut buf = Vec::new();
        snap.wire_encode(&mut buf);
        if let Some(conn) = self.shell.as_mut() {
            conn.send_projection_push(shell_face::SWITCHER, buf);
        }
    }

    pub(super) fn summon_switcher(&mut self) {
        if self.opts.native_windows
            || self.shell.is_none()
            || self.has_panel()
            || self.ws.show_desktop
        {
            return;
        }
        let mru = self.window_mru();
        if mru.is_empty() {
            return;
        }
        // F-02: Snapshot exact `(slot -> generation)` at summon time so
        // stale-generation confirm injections are strictly rejected.
        self.ws.switcher_gens.clear();
        for s in &self.spawned {
            if let Some(slot) = s.record.slot {
                if s.available() && (s.workspace == self.ws.current || s.all_workspaces) {
                    self.ws.switcher_gens.insert(slot, s.record.generation);
                }
            }
        }
        self.ws.switcher = Some(SwitcherSnapshot {
            visible: true,
            hosted: true,
            mru_wids: mru.iter().map(|w| w.wid.clone()).collect(),
            mru_titles: mru.iter().map(|w| w.title.clone()).collect(),
            mru_icons: mru.iter().map(|w| w.icon.clone()).collect(),
            // Private windows never expose thumbnails (AC-02).
            mru_thumbs: mru
                .iter()
                .map(|w| {
                    let is_priv = w
                        .wid
                        .parse::<u64>()
                        .ok()
                        .and_then(|slot| self.spawned.iter().find(|s| s.record.slot == Some(slot)))
                        .is_some_and(|s| s.private);
                    if is_priv { String::new() } else { String::new() }
                })
                .collect(),
            wm_mru: mru,
            events: Vec::new(),
        });
        self.switcher_event(ShellEvent::RebuildMru);
        self.sync_shell_projection(false);
    }

    pub(super) fn finish_switcher(&mut self, target: Option<u64>) {
        let Some(snapshot) = self.ws.switcher.take() else {
            return;
        };
        let gens = std::mem::take(&mut self.ws.switcher_gens);
        if self.has_trusted_modal() {
            self.sync_shell_projection(false);
            return;
        }
        if let Some(slot) = target.filter(|id| {
            let expected_gen = gens.get(id).copied();
            snapshot.mru_wids.contains(&id.to_string())
                && self.spawned.iter().any(|a| {
                    a.record.slot == Some(*id)
                        && expected_gen == Some(a.record.generation)
                        && (a.workspace == self.ws.current || a.all_workspaces)
                        && a.available()
                })
        }) {
            self.raise_slot(slot);
        }
        self.sync_shell_projection(false);
    }

    pub(super) fn dismiss_panel(&mut self) {
        if let Some(picker) = self.picker.take() {
            self.ws.show_desktop = picker.was_exposed;
        } else if self.ws.switcher.is_some() {
            self.finish_switcher(None);
        } else if self.ws.chrome_open || self.desktop_menu() {
            let wid = if self.desktop_menu() {
                BG_WID
            } else {
                CHROME_WID
            };
            if let Some(c) = self.shell.as_mut() {
                let _ = c.end.send(&ProtocolMsg::Input(InputMsg::KeyPressed {
                    wid,
                    key: 27,
                    modifiers: 0,
                }));
            }
        } else if conn_notes_visible(self) {
            self.close_notes_panel("dismiss");
            return;
        } else if self.tray.panel_open || self.tray.clock_popover_open {
            self.close_tray_panels("dismiss");
            return;
        } else if conn_dashboard_visible(self) {
            self.set_dashboard_visible(false);
        }
        self.sync_shell_projection(false);
    }

    pub(super) fn keyboard(&mut self, event: &KeyEvent) {
        let slot = self.focus_slot().filter(|s| {
            self.win(*s)
                .and_then(|w| w.client.as_ref())
                .is_some_and(|c| c.inner.wid.is_some())
        });
        let panel = self.has_panel();
        let Some(route) = self
            .ws
            .route_key(event, slot, panel, !self.opts.native_windows)
        else {
            return;
        };
        if self.trace_ux {
            let (kind, dest, paired) = match &route.target {
                KeyTarget::App(s, input) => (
                    "app",
                    Some(*s),
                    matches!(input, LiveInput::KeyPressed { .. }),
                ),
                KeyTarget::Shell(_) => ("shell", None, false),
                KeyTarget::Drop => ("drop", None, false),
            };
            eprintln!(
                "[ux-input] {}",
                serde_json::json!({"ws": self.ws.current, "slot": dest, "route":kind,
                    "phase":route.phase, "seq":route.seq, "paired":paired})
            );
        }
        match route.target {
            KeyTarget::App(slot, input) => {
                if let Some((tid, t_in, _)) = self.ws.pending_key_ready.take() {
                    let t_ready = self.ws.elapsed_ms();
                    if self.trace_ux || std::env::var_os("AUTO_OS_RQ_METRICS").is_some() {
                        eprintln!(
                            "[ux-motion] {}",
                            serde_json::json!({
                                "action": "target_key_ready",
                                "tid": tid,
                                "slot": slot,
                                "t_input_ms": t_in,
                                "t_target_key_ready_ms": t_ready,
                            })
                        );
                    }
                }
                self.forward_live(Some(slot), &input);
            }
            KeyTarget::Drop | KeyTarget::Shell(ShellKey::Consume) => {}
            KeyTarget::Shell(ShellKey::Dismiss) => self.dismiss_panel(),
            KeyTarget::Shell(ShellKey::Switcher(event)) => self.switcher_event(event),
            KeyTarget::Shell(ShellKey::Summon) => self.summon_switcher(),
            KeyTarget::Shell(ShellKey::Add) => self.add_workspace(),
            KeyTarget::Shell(ShellKey::ToggleDesktop) => {
                self.select_workspace(self.ws.current, !self.ws.show_desktop)
            }
            KeyTarget::Shell(ShellKey::Neighbor { right, moving }) => {
                if let Some(id) = self.ws.neighbor(right) {
                    if moving {
                        if let Some(slot) = self.focus_slot() {
                            self.move_slot(slot, id);
                        }
                    } else {
                        self.select_workspace(id, false);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::{key::Code, key::Named, Key, Location, Modifiers};

    fn key_cycle(code: Code, key: Key, modifiers: Modifiers, released: Modifiers) -> [KeyEvent; 3] {
        let physical_key = Physical::Code(code);
        let location = Location::Standard;
        let press = |repeat| KeyEvent::KeyPressed {
            key: key.clone(),
            modified_key: key.clone(),
            physical_key,
            location,
            modifiers,
            text: match &key {
                Key::Character(text) => Some(text.clone()),
                _ => None,
            },
            repeat,
        };
        [
            press(false),
            press(true),
            KeyEvent::KeyReleased {
                key: key.clone(),
                modified_key: key,
                physical_key,
                location,
                modifiers: released,
            },
        ]
    }

    #[test]
    fn key_press_owns_repeats_and_release_across_switch_empty_and_close() {
        let none = Modifiers::empty();
        // F6 from Notes, BackSpace from an empty desk, then close/reopen on
        // the same desk with a new slot. No event may reach the new owner.
        for (code, name, from, slot) in [
            (Code::F6, Named::F6, 1, Some(1)),
            (Code::Backspace, Named::Backspace, 3, None),
            (Code::F6, Named::F6, 2, Some(2)),
            (Code::F6, Named::F6, 1, Some(3)), // same child, different workspace
        ] {
            let mut ws = Workspaces {
                current: from,
                ..Workspaces::default()
            };
            let [down, repeat, up] = key_cycle(code, name.into(), none, none);
            let original = ws.route_key(&down, slot, false, true).unwrap();
            match slot {
                Some(s) => assert!(matches!(original.target, KeyTarget::App(id, _) if id == s)),
                None => assert_eq!(original.target, KeyTarget::Drop),
            }
            ws.current = 2;
            for event in [&repeat, &up] {
                let route = ws.route_key(event, Some(3), false, true).unwrap();
                assert_eq!(route.seq, original.seq);
                assert_eq!(route.target, KeyTarget::Drop);
            }
            // A fresh press, normal repeat and matching key-up still reach 3.
            for (phase, event) in [("down", &down), ("repeat", &repeat), ("up", &up)] {
                let route = ws.route_key(event, Some(3), false, true).unwrap();
                assert_eq!(route.phase, phase);
                assert_eq!(route.seq, Some(2));
                let KeyTarget::App(3, input) = route.target else {
                    panic!("lost {phase}")
                };
                let wire = rqhost::live_input_msgs(23, &input);
                let key = rqhost::named_key_vk(&name).unwrap();
                let expected = if phase == "up" {
                    InputMsg::KeyReleased {
                        wid: 23,
                        key,
                        modifiers: 0,
                    }
                } else {
                    InputMsg::KeyPressed {
                        wid: 23,
                        key,
                        modifiers: 0,
                    }
                };
                assert_eq!(wire, [expected]);
            }
        }
    }

    #[test]
    fn key_ownership_does_not_revive_after_focus_or_panel_round_trip() {
        let mut ws = Workspaces::default();
        let none = Modifiers::empty();
        let [down, repeat, up] = key_cycle(Code::F6, Named::F6.into(), none, none);
        let route = |ws: &mut Workspaces, event: &KeyEvent, panel| {
            ws.route_key(event, Some(1), panel, true).unwrap().target
        };
        assert!(matches!(route(&mut ws, &down, false), KeyTarget::App(1, _)));
        ws.cancel_key_owners();
        assert_eq!(route(&mut ws, &repeat, false), KeyTarget::Drop);
        assert_eq!(route(&mut ws, &up, false), KeyTarget::Drop);
        assert_eq!(
            route(&mut ws, &down, true),
            KeyTarget::Shell(ShellKey::Consume)
        );
        assert_eq!(route(&mut ws, &up, false), KeyTarget::Drop);
        assert!(matches!(route(&mut ws, &down, false), KeyTarget::App(1, _)));
        let _ = ws.set_host_focus(false, None);
        assert_eq!(route(&mut ws, &down, false), KeyTarget::Drop);
        let _ = ws.set_host_focus(true, None);
        assert_eq!(route(&mut ws, &repeat, false), KeyTarget::Drop);
        assert_eq!(route(&mut ws, &up, false), KeyTarget::Drop);
    }

    #[test]
    fn desktop_shortcuts_rearm_in_either_release_order_without_repeating() {
        let chord = Modifiers::CTRL | Modifiers::ALT;
        for (code, letter, action) in [
            (Code::KeyD, "d", ShellKey::ToggleDesktop),
            (Code::KeyN, "n", ShellKey::Add),
        ] {
            let expected = KeyTarget::Shell(action);
            for released in [Modifiers::empty(), chord] {
                let [down, repeat, up] =
                    key_cycle(code, Key::Character(letter.into()), chord, released);
                let mut ws = Workspaces::default();
                let route = |ws: &mut Workspaces, event: &KeyEvent| {
                    ws.route_key(event, Some(1), false, true).unwrap()
                };
                for seq in 1..=2 {
                    let start = route(&mut ws, &down);
                    assert_eq!(start.target, expected);
                    assert_eq!(start.seq, Some(seq));
                    assert_eq!(route(&mut ws, &repeat).target, KeyTarget::Drop);
                    if released.is_empty() {
                        // Holding the letter after releasing modifiers cannot type text.
                        let [_, plain_repeat, _] =
                            key_cycle(code, Key::Character(letter.into()), released, released);
                        assert_eq!(route(&mut ws, &plain_repeat).target, KeyTarget::Drop);
                    }
                    let end = route(&mut ws, &up);
                    assert_eq!(end.seq, start.seq);
                    assert_eq!(end.target, KeyTarget::Drop);
                }
                assert_eq!(route(&mut ws, &down).target, expected);
                let _ = ws.set_host_focus(false, None);
                let _ = ws.set_host_focus(true, None);
                #[cfg(all(target_os = "linux", feature = "linux-x11"))]
                apply_keymap(&mut ws, &[]); // chord released outside the host window
                assert_eq!(route(&mut ws, &down).target, expected);
            }
        }
    }

    #[cfg(all(target_os = "linux", feature = "linux-x11"))]
    fn apply_keymap(ws: &mut Workspaces, xcodes: &[usize]) {
        let mut keys = [0; 32];
        for &code in xcodes {
            keys[code / 8] |= 1 << (code % 8);
        }
        let released = x11_keys::released(&ws.interrupted_keys(), Some(keys));
        ws.keys_released_away(ws.focus_generation, &released);
    }

    #[cfg(all(target_os = "linux", feature = "linux-x11"))]
    #[test]
    fn x11_unmarked_repeat_cannot_transfer_text_or_revive_a_shortcut() {
        let none = Modifiers::empty();
        let chord = Modifiers::CTRL | Modifiers::ALT;
        // X keycodes from the physical replay. The first repeat after focus
        // has the same event shape as a fresh down, including repeat=false.
        for (physical, key, mods, xcode, target) in [
            (
                Code::Digit7,
                "7",
                none,
                16,
                KeyTarget::App(1, LiveInput::Chars { text: "7".into() }),
            ),
            (
                Code::KeyD,
                "d",
                chord,
                40,
                KeyTarget::Shell(ShellKey::ToggleDesktop),
            ),
            (Code::KeyN, "n", chord, 57, KeyTarget::Shell(ShellKey::Add)),
        ] {
            let [down, repeat, up] = key_cycle(physical, Key::Character(key.into()), mods, none);
            for (workspace, slot) in [(1, 1), (1, 2), (2, 2)] {
                let mut ws = Workspaces::default();
                let start = ws.route_key(&down, Some(1), false, true).unwrap();
                assert_eq!(start.target, target);
                ws.current = workspace;
                let _ = ws.set_host_focus(false, None);
                let _ = ws.set_host_focus(true, None);
                let route = |ws: &mut Workspaces, event| {
                    ws.route_key(event, Some(slot), false, true).unwrap()
                };
                // The window callback may arrive after the next OS event.
                assert_eq!(route(&mut ws, &down).target, KeyTarget::Drop);
                apply_keymap(&mut ws, &[xcode]);
                for event in [&down, &repeat, &up] {
                    let cancelled = route(&mut ws, event);
                    assert_eq!(cancelled.seq, start.seq);
                    assert_eq!(cancelled.target, KeyTarget::Drop);
                }
                let fresh = route(&mut ws, &down);
                assert_eq!(fresh.seq, Some(2));
                if mods.is_empty() {
                    assert_eq!(
                        fresh.target,
                        KeyTarget::App(slot, LiveInput::Chars { text: "7".into() })
                    );
                } else {
                    assert_eq!(fresh.target, target);
                }
            }
        }
    }

    #[cfg(all(target_os = "linux", feature = "linux-x11"))]
    #[test]
    fn x11_external_release_rearms_only_the_released_key() {
        let none = Modifiers::empty();
        let [seven, _, up] = key_cycle(Code::Digit7, Key::Character("7".into()), none, none);
        let [f6, _, _] = key_cycle(Code::F6, Named::F6.into(), none, none);
        let mut ws = Workspaces::default();
        let route = |ws: &mut Workspaces, event| ws.route_key(event, Some(1), false, true).unwrap();
        assert_eq!(route(&mut ws, &seven).seq, Some(1));
        assert_eq!(route(&mut ws, &f6).seq, Some(2));
        let _ = ws.set_host_focus(false, None);
        let _ = ws.set_host_focus(true, None);
        apply_keymap(&mut ws, &[16]); // F6 went up outside, 7 did not
        let fresh = route(&mut ws, &f6);
        assert_eq!(fresh.seq, Some(3));
        assert!(matches!(
            fresh.target,
            KeyTarget::App(1, LiveInput::KeyPressed { key: 117, .. })
        ));
        assert_eq!(route(&mut ws, &seven).target, KeyTarget::Drop);
        assert_eq!(route(&mut ws, &up).seq, Some(1));
    }

    #[cfg(all(target_os = "linux", feature = "linux-x11"))]
    #[test]
    fn x11_release_away_allows_immediate_repress_before_focus_reply() {
        let mut ws = Workspaces::default();
        let id = Some(iced::window::Id::unique());
        let none = Modifiers::empty();
        let [down, _, up] = key_cycle(Code::F6, Named::F6.into(), none, none);
        let route = |ws: &mut Workspaces, event| ws.route_key(event, Some(1), false, true).unwrap();
        let old = route(&mut ws, &down);
        assert!(ws.check_away_release(id).is_none());
        let _ = ws.set_host_focus(false, id);
        assert!(ws.check_away_release(id).is_some());
        apply_keymap(&mut ws, &[72]); // F6 still down
        assert_eq!(ws.held.len(), 1);
        apply_keymap(&mut ws, &[]); // released during the excursion
        assert!(ws.check_away_release(id).is_none());
        let _ = ws.set_host_focus(true, id);
        let fresh = route(&mut ws, &down);
        assert_ne!(fresh.seq, old.seq);
        assert!(matches!(
            fresh.target,
            KeyTarget::App(1, LiveInput::KeyPressed { .. })
        ));
        assert!(matches!(route(&mut ws, &up).target, KeyTarget::App(1, _)));
    }

    #[cfg(all(target_os = "linux", feature = "linux-x11"))]
    #[test]
    fn x11_late_or_failed_focus_query_cannot_retire_another_press() {
        let none = Modifiers::empty();
        let [down, repeat, up] = key_cycle(Code::F6, Named::F6.into(), none, none);
        let mut ws = Workspaces::default();
        let route = |ws: &mut Workspaces, event| ws.route_key(event, Some(1), false, true).unwrap();
        let refocus = |ws: &mut Workspaces| {
            let _ = ws.set_host_focus(false, None);
            let _ = ws.set_host_focus(true, None);
            ws.focus_generation
        };
        let start = route(&mut ws, &down);
        let first = refocus(&mut ws);
        let interrupted = ws.interrupted_keys();
        let released = x11_keys::released(&interrupted, Some([0; 32]));
        let second = refocus(&mut ws);
        ws.keys_released_away(first, &released);
        ws.keys_released_away(second, &x11_keys::released(&interrupted, None));
        let cancelled = route(&mut ws, &down);
        assert_eq!(cancelled.seq, start.seq);
        assert_eq!(cancelled.target, KeyTarget::Drop);
        assert_eq!(route(&mut ws, &up).target, KeyTarget::Drop);
        let fresh = route(&mut ws, &down);
        ws.keys_released_away(second, &released);
        assert_eq!(route(&mut ws, &repeat).seq, fresh.seq);
        assert!(matches!(route(&mut ws, &up).target, KeyTarget::App(1, _)));
    }

    #[test]
    fn plain_text_and_modified_keys_keep_their_original_wire_channel() {
        let mut ws = Workspaces::default();
        let none = Modifiers::empty();
        let key = Key::Character("c".into());
        let [down, repeat, up] = key_cycle(Code::KeyC, key.clone(), none, none);
        let route = |ws: &mut Workspaces, event: &KeyEvent| {
            ws.route_key(event, Some(1), false, true).unwrap().target
        };
        assert!(rqhost::live_inputs_from_keyboard(&up).is_empty());
        for event in [&down, &repeat] {
            assert_eq!(
                route(&mut ws, event),
                KeyTarget::App(1, LiveInput::Chars { text: "c".into() })
            );
        }
        assert_eq!(route(&mut ws, &up), KeyTarget::Drop);
        let [down, _, up] = key_cycle(Code::KeyC, key, Modifiers::CTRL, none);
        assert_eq!(
            route(&mut ws, &down),
            KeyTarget::App(
                1,
                LiveInput::KeyPressed {
                    key: 67,
                    modifiers: 2
                }
            )
        );
        assert_eq!(route(&mut ws, &repeat), KeyTarget::Drop);
        assert_eq!(
            route(&mut ws, &up),
            KeyTarget::App(
                1,
                LiveInput::KeyReleased {
                    key: 67,
                    modifiers: 0
                }
            )
        );
    }

    #[test]
    fn workspace_records_are_exact_and_slots_are_not_app_ids() {
        use DesktopBusCmd::*;
        for (raw, cmd) in [
            ("workspace_add", WorkspaceAdd),
            ("workspace\t2", Workspace(2)),
            ("send_to\t31\t2", MoveTo(31, 2)),
            ("show_desktop", ShowDesktop(true)),
            ("showdesk_return", ShowDesktop(false)),
            ("switcher_toggle", Switcher),
            ("send_to\t015-notes\t2", Other),
            ("send_to\t1\t0", Other),
            ("send_to\t2\t1\t3", Other),
            ("workspace\t", Other),
            ("workspace\t-1", Other),
            ("workspace_add\t2", Other),
            ("focus\t1\t2", Other),
            ("close\tNN2", Other),
            ("win_min\t0", Other),
        ] {
            assert_eq!(parse_desktop_bus_cmd(raw), cmd, "{raw}");
        }
    }

    #[test]
    fn cancelled_input_does_not_spill_into_the_next_workspace() {
        let mut ws = Workspaces::default();
        ws.consume_release(MouseButton::Left);
        assert!(!ws.take_release(MouseButton::Right));
        assert!(ws.take_release(MouseButton::Left));
        assert!(!ws.take_release(MouseButton::Left));
        let commit = LiveInput::ImeCommit { text: "中".into() };
        let preedit = LiveInput::ImePreedit {
            text: "zhong".into(),
            selection: None,
        };
        assert!(!ws.discard_old_ime(&preedit));
        ws.cancel_composition();
        ws.cancel_composition();
        assert!(ws.discard_old_ime(&LiveInput::ImePreedit {
            text: String::new(),
            selection: None
        }));
        assert!(ws.discard_old_ime(&commit));
        assert!(!ws.discard_old_ime(&commit));
        assert!(!ws.discard_old_ime(&preedit));
        ws.cancel_composition();
        assert!(!ws.discard_old_ime(&preedit));
        assert!(!ws.discard_old_ime(&commit));
    }

    #[test]
    fn workspace_switch_keeps_ids_and_has_no_phantom_desktop() {
        let mut ws = Workspaces::default();
        assert_eq!(ws.neighbor(true), None);
        ws.count = 2;
        assert_eq!(ws.neighbor(true), Some(2));
        assert_eq!(ws.neighbor(false), None);
        ws.current = 2;
        ws.show_desktop = true;
        assert_eq!(ws.neighbor(true), None);
        assert_eq!(ws.neighbor(false), Some(1));
        assert_eq!(
            ws.entries()
                .iter()
                .map(|w| (w.id, w.current))
                .collect::<Vec<_>>(),
            [(1, false), (2, true)]
        );
    }
}
