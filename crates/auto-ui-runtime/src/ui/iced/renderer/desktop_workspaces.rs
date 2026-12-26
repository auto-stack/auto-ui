//! Workspace state for the compiled Shell. A slot is allocated once per child,
//! never recycled. The owning process and renderer stay alive while off screen.
use super::*;
use crate::ui::shell_projection::SwitcherSnapshot;
use rqhost::LiveInput;

#[derive(Debug)]
pub(super) struct Workspaces {
    pub(super) current: usize,
    pub(super) count: usize,
    pub(super) show_desktop: bool,
    pub(super) switcher: Option<SwitcherSnapshot>,
    pub(super) chrome_open: bool,
    pub(super) active: bool,
    owner: Option<u64>,
    pub(super) consumed: BTreeSet<u32>,
    pending_releases: u8,
    // A composition is for one client only, even if the platform commits
    // after focus moved, or returns to that client before delivering it.
    composing: bool,
    cancelled: bool,
}

impl Default for Workspaces {
    fn default() -> Self {
        Self {
            current: 1,
            count: 1,
            show_desktop: false,
            switcher: None,
            chrome_open: false,
            active: true,
            owner: None,
            consumed: BTreeSet::new(),
            pending_releases: 0,
            composing: false,
            cancelled: false,
        }
    }
}

impl Workspaces {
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

    fn discard_old_ime(&mut self, input: &LiveInput) -> bool {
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
            || self.ws.chrome_open
            || conn_notes_visible(self)
            || conn_dashboard_visible(self)
    }

    pub(super) fn reconcile_focus(&mut self) {
        let next = self.focus_slot();
        if next == self.ws.owner {
            return;
        }
        self.cancel_capture();
        self.ws.cancel_composition();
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
        if let Some(capture) = self.capture.take() {
            let button = match capture {
                Capture::Content(_, button) => button,
                _ => MouseButton::Left,
            };
            self.ws.consume_release(button);
        }
    }

    pub(super) fn add_workspace(&mut self) {
        if self.opts.native_windows {
            return;
        }
        if let Some(n) = self.ws.count.checked_add(1) {
            self.ws.count = n;
            self.sync_shell_projection(false);
        }
    }

    pub(super) fn select_workspace(&mut self, id: usize, show_desktop: bool) {
        if self.opts.native_windows || !(1..=self.ws.count).contains(&id) {
            return;
        }
        self.cancel_capture();
        self.ws.current = id;
        self.ws.show_desktop = show_desktop;
        self.sync_shell_projection(false);
    }

    pub(super) fn move_slot(&mut self, slot: u64, target: usize) {
        if self.opts.native_windows || !(1..=self.ws.count).contains(&target) {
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
        self.ws.switcher = Some(SwitcherSnapshot {
            visible: true,
            hosted: true,
            mru_wids: mru.iter().map(|w| w.wid.clone()).collect(),
            mru_titles: mru.iter().map(|w| w.title.clone()).collect(),
            mru_icons: mru.iter().map(|w| w.icon.clone()).collect(),
            mru_thumbs: vec![String::new(); mru.len()],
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
        if let Some(slot) = target.filter(|id| {
            snapshot.mru_wids.contains(&id.to_string())
                && self.spawned.iter().any(|a| {
                    a.record.slot == Some(*id) && a.workspace == self.ws.current && a.available()
                })
        }) {
            self.raise_slot(slot);
        }
        self.sync_shell_projection(false);
    }

    pub(super) fn dismiss_panel(&mut self) {
        if self.ws.switcher.is_some() {
            self.finish_switcher(None);
        } else if self.ws.chrome_open {
            if let Some(c) = self.shell.as_mut() {
                let _ = c.end.send(&ProtocolMsg::Input(InputMsg::KeyPressed {
                    wid: CHROME_WID,
                    key: 27,
                    modifiers: 0,
                }));
            }
        } else if conn_notes_visible(self) {
            if let Some(conn) = self.shell.as_mut() {
                conn.notes_visible = false;
            }
            self.push_notes_surface();
        } else if conn_dashboard_visible(self) {
            self.set_dashboard_visible(false);
        }
        self.sync_shell_projection(false);
    }

    // Never forward the matching key-up to the window that just gained focus.
    pub(super) fn desktop_input(&mut self, input: &LiveInput) -> bool {
        if self.ws.discard_old_ime(input) || !self.ws.active {
            return true;
        }
        if let LiveInput::KeyReleased { key, .. } = input {
            if self.ws.consumed.remove(key) {
                return true;
            }
        }
        let LiveInput::KeyPressed { key, modifiers } = *input else {
            return self.has_panel();
        };
        if self.ws.consumed.contains(&key) && matches!(key, 68 | 78) {
            return true;
        }
        let ctrl_tab = key == 9 && modifiers & !1 == 2;
        if self.has_panel() {
            if key == 27 {
                self.dismiss_panel();
            } else if self.ws.switcher.is_some() {
                match key {
                    9 if modifiers & 1 != 0 => self.switcher_event(ShellEvent::Back),
                    9 | 39 | 40 => self.switcher_event(ShellEvent::Advance),
                    37 | 38 => self.switcher_event(ShellEvent::Back),
                    13 => self.switcher_event(ShellEvent::Pick),
                    _ => {}
                }
            }
        } else if !self.opts.native_windows && ctrl_tab {
            self.summon_switcher();
        } else if !self.opts.native_windows && modifiers & !1 == 6 {
            match key {
                78 if modifiers == 6 => self.add_workspace(),
                68 if modifiers == 6 => {
                    self.select_workspace(self.ws.current, !self.ws.show_desktop)
                }
                37 | 39 => {
                    if let Some(id) = self.ws.neighbor(key == 39) {
                        if modifiers & 1 != 0 {
                            if let Some(slot) = self.focus_slot() {
                                self.move_slot(slot, id);
                            }
                        } else {
                            self.select_workspace(id, false);
                        }
                    }
                }
                _ => return false,
            }
        } else {
            return false;
        }
        self.ws.consumed.insert(key);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
