//! PLAN-118 (UX-02): Host-side bridge connecting `ui::desktop_layout` to
//! `DesktopHostState` (geometry, edit session, 6px drag gate, keyboard edit
//! routing, showcase/staging view, and `[ux-layout]` trace lines).

use super::*;
use crate::ui::desktop_layout::{
    self, AdaptedGridView, DesktopLayoutDoc, EditKey, EditSession, EscapeResult, GridInsets,
    GridMetrics, LayoutKey, LayoutStore, LegacyInputs, LegacyWidgetCandidate, LoadOutcome,
    WallpaperSlots, WriteFault,
};
use iced::keyboard::{key::Named, Event as KeyEvent, Key};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct DesktopGridState {
    pub(super) doc: DesktopLayoutDoc,
    pub(super) store: Option<LayoutStore>,
    pub(super) edit: Option<EditSession>,
    pub(super) drag_origin: Option<(String, f32, f32)>,
    pub(super) metrics: GridMetrics,
    pub(super) adapted: AdaptedGridView,
    pub(super) notice: Option<String>,
    pub(super) user: String,
    pub(super) scale: f32,
}

impl DesktopGridState {
    pub(super) fn boot(
        viewport: Size,
        scale: f32,
        config: &DesktopConfig,
        registry: &[AppRegistryEntry],
        widgets: &[DashboardFace],
    ) -> Self {
        let insets = GridInsets {
            bar_bottom: SHELL_BAND_H,
            ..Default::default()
        };
        let metrics = GridMetrics::compute(viewport.width, viewport.height, insets);
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .unwrap_or_else(|_| "user".to_string());
        let layout_path = resolve_layout_file_path();
        let store = layout_path.map(LayoutStore::new);
        let mut notice = None;

        let doc = if let Some(st) = store.as_ref() {
            match st.load_or_recover() {
                LoadOutcome::Loaded(d) => d,
                LoadOutcome::RecoveredFromBackup { doc, reason, .. } => {
                    eprintln!("[ux-layout] recovered layout from .bak: {reason}");
                    notice = Some(format!("Recovered layout from backup ({reason})"));
                    doc
                }
                LoadOutcome::FallbackLegacy { reason, .. } => {
                    let inputs = collect_legacy_inputs(
                        &user,
                        viewport,
                        scale,
                        metrics,
                        config,
                        registry,
                        widgets,
                    );
                    if !inputs.storage.is_empty() {
                        match st.commit_legacy_migration_once(&inputs) {
                            Ok((migrated, _)) => migrated,
                            Err(err) => {
                                eprintln!("[ux-layout] legacy migration deferred ({reason}): {err:?}");
                                desktop_layout::preview_legacy_migration(&inputs).candidate_doc
                            }
                        }
                    } else {
                        DesktopLayoutDoc::default()
                    }
                }
            }
        } else {
            DesktopLayoutDoc::default()
        };

        let mut state = Self {
            doc,
            store,
            edit: None,
            drag_origin: None,
            metrics,
            adapted: AdaptedGridView::default(),
            notice,
            user,
            scale,
        };
        state.refresh_adapted(1, &config.wallpaper_path);
        state
    }

    #[cfg(test)]
    pub(super) fn for_test(viewport: Size) -> Self {
        let insets = GridInsets {
            bar_bottom: SHELL_BAND_H,
            ..Default::default()
        };
        let metrics = GridMetrics::compute(viewport.width, viewport.height, insets);
        Self {
            doc: DesktopLayoutDoc::default(),
            store: None,
            edit: None,
            drag_origin: None,
            metrics,
            adapted: AdaptedGridView::default(),
            notice: None,
            user: "test".to_string(),
            scale: 1.0,
        }
    }

    pub(super) fn is_editing(&self) -> bool {
        self.edit.is_some()
    }

    pub(super) fn output_profile(&self) -> String {
        format!(
            "{}x{}@{:.2}",
            self.metrics.viewport_w.round() as u32,
            self.metrics.viewport_h.round() as u32,
            self.scale
        )
    }

    pub(super) fn active_key(&self, ws_id: usize, wallpaper: &str) -> LayoutKey {
        LayoutKey::new(&self.user, ws_id, self.output_profile(), wallpaper)
    }

    pub(super) fn sync_viewport(
        &mut self,
        viewport: Size,
        scale: f32,
        ws_id: usize,
        wallpaper: &str,
    ) {
        self.scale = scale;
        let insets = GridInsets {
            bar_bottom: SHELL_BAND_H,
            ..Default::default()
        };
        self.metrics = GridMetrics::compute(viewport.width, viewport.height, insets);
        if let Some(sess) = self.edit.as_mut() {
            sess.cols = self.metrics.cols;
            sess.rows = self.metrics.rows;
        }
        self.refresh_adapted(ws_id, wallpaper);
    }

    pub(super) fn refresh_adapted(&mut self, ws_id: usize, wallpaper: &str) {
        let key = self.active_key(ws_id, wallpaper).encode();
        let active_doc = self.edit.as_ref().map_or(&self.doc, |e| &e.draft);
        if let Some(sheet) = active_doc.sheets.get(&key) {
            self.adapted =
                desktop_layout::adapt_sheet_for_grid(sheet, self.metrics.cols, self.metrics.rows);
        } else {
            self.adapted = AdaptedGridView {
                cols: self.metrics.cols,
                rows: self.metrics.rows,
                visible: Vec::new(),
                staged: Vec::new(),
            };
        }
    }

    pub(super) fn enter_edit(&mut self, ws_id: usize, wallpaper: &str, trace: bool) {
        if self.edit.is_some() {
            return;
        }
        let key = self.active_key(ws_id, wallpaper);
        let fallback = LayoutKey::new(&self.user, 1, self.output_profile(), "");
        self.doc.ensure_sheet(&key, Some(&fallback));
        let encoded = key.encode();
        self.edit = Some(EditSession::start(
            &self.doc,
            encoded,
            self.metrics.cols,
            self.metrics.rows,
        ));
        self.refresh_adapted(ws_id, wallpaper);
        self.trace("edit_enter", ws_id, wallpaper, trace);
    }

    pub(super) fn commit_edit(&mut self, ws_id: usize, wallpaper: &str, trace: bool) {
        let Some(sess) = self.edit.take() else {
            return;
        };
        if let Some(candidate) = sess.finish() {
            if let Some(store) = self.store.as_ref() {
                match store.save_checked(&self.doc, &candidate, WriteFault::None) {
                    Ok(saved) => {
                        self.doc = saved;
                        self.notice = None;
                    }
                    Err(err) => {
                        eprintln!("[ux-layout] save failed: {err:?}");
                        self.notice = Some(format!("Layout save failed: {err:?}"));
                    }
                }
            } else {
                self.doc = candidate;
            }
        }
        self.drag_origin = None;
        self.refresh_adapted(ws_id, wallpaper);
        self.trace("edit_commit", ws_id, wallpaper, trace);
    }

    pub(super) fn cancel_edit(&mut self, ws_id: usize, wallpaper: &str, trace: bool) {
        if self.edit.take().is_some() {
            self.drag_origin = None;
            self.refresh_adapted(ws_id, wallpaper);
            self.trace("edit_cancel", ws_id, wallpaper, trace);
        }
    }

    pub(super) fn toggle_edit(&mut self, ws_id: usize, wallpaper: &str, trace: bool) {
        if self.edit.is_some() {
            self.commit_edit(ws_id, wallpaper, trace);
        } else {
            self.enter_edit(ws_id, wallpaper, trace);
        }
    }

    pub(super) fn undo(&mut self, ws_id: usize, wallpaper: &str, trace: bool) {
        if let Some(sess) = self.edit.as_mut() {
            if sess.undo() {
                self.refresh_adapted(ws_id, wallpaper);
                self.trace("edit_undo", ws_id, wallpaper, trace);
            }
        }
    }

    pub(super) fn redo(&mut self, ws_id: usize, wallpaper: &str, trace: bool) {
        if let Some(sess) = self.edit.as_mut() {
            if sess.redo() {
                self.refresh_adapted(ws_id, wallpaper);
                self.trace("edit_redo", ws_id, wallpaper, trace);
            }
        }
    }

    pub(super) fn on_focus_loss(&mut self) {
        self.drag_origin = None;
        if let Some(sess) = self.edit.as_mut() {
            sess.on_focus_loss();
        }
    }

    pub(super) fn begin_drag(&mut self, id: String, x: f32, y: f32) {
        self.drag_origin = Some((id.clone(), x, y));
        if let Some(sess) = self.edit.as_mut() {
            let oid = if sess.draft.objects.contains_key(&id) {
                id
            } else {
                format!("shortcut:{id}")
            };
            sess.select_single(&oid);
            let _ = sess.begin_drag(vec![oid], x, y);
        }
    }

    pub(super) fn drop_at(
        &mut self,
        id: &str,
        x: f32,
        y: f32,
        ws_id: usize,
        wallpaper: &str,
        trace: bool,
    ) -> bool {
        let Some((orig_id, sx, sy)) = self.drag_origin.take() else {
            return false;
        };
        if orig_id != id || !desktop_layout::drag_exceeds_threshold(sx, sy, x, y) {
            if let Some(sess) = self.edit.as_mut() {
                sess.cancel_gesture();
            }
            return false;
        }
        if let Some(sess) = self.edit.as_mut() {
            let oid = if sess.draft.objects.contains_key(id) {
                id.to_string()
            } else {
                format!("shortcut:{id}")
            };
            if let Some((tc, tr)) = self.metrics.hit_cell_logical(x, y) {
                if let Some(p) = sess
                    .draft
                    .sheets
                    .get(&sess.sheet_key)
                    .and_then(|s| s.find(&oid))
                {
                    let dc = tc as isize - p.col as isize;
                    let dr = tr as isize - p.row as isize;
                    sess.update_drag(x, y, dc, dr);
                    let moved = sess.end_drag().unwrap_or(false);
                    if moved {
                        self.refresh_adapted(ws_id, wallpaper);
                        self.trace("edit_drag_move", ws_id, wallpaper, trace);
                    }
                    return moved;
                }
            }
            sess.cancel_gesture();
            return false;
        }
        false
    }

    pub(super) fn handle_key(
        &mut self,
        ev: &KeyEvent,
        ws_id: usize,
        wallpaper: &str,
        trace: bool,
    ) -> bool {
        if self.edit.is_none() {
            return false;
        }
        let KeyEvent::KeyPressed {
            key, modifiers, ..
        } = ev
        else {
            return true;
        };
        let edit_key = match key {
            Key::Named(Named::Escape) => Some(EditKey::Escape),
            Key::Named(Named::Enter) => Some(EditKey::Enter),
            Key::Named(Named::Delete) => Some(EditKey::Delete),
            Key::Named(Named::ArrowLeft) => Some(if modifiers.shift() {
                EditKey::ShiftLeft
            } else {
                EditKey::Left
            }),
            Key::Named(Named::ArrowRight) => Some(if modifiers.shift() {
                EditKey::ShiftRight
            } else {
                EditKey::Right
            }),
            Key::Named(Named::ArrowUp) => Some(if modifiers.shift() {
                EditKey::ShiftUp
            } else {
                EditKey::Up
            }),
            Key::Named(Named::ArrowDown) => Some(if modifiers.shift() {
                EditKey::ShiftDown
            } else {
                EditKey::Down
            }),
            Key::Character(c) if modifiers.control() && c.eq_ignore_ascii_case("z") => {
                Some(if modifiers.shift() {
                    EditKey::Redo
                } else {
                    EditKey::Undo
                })
            }
            Key::Character(c) if modifiers.control() && c.eq_ignore_ascii_case("y") => {
                Some(EditKey::Redo)
            }
            _ => None,
        };
        let Some(ek) = edit_key else {
            return true;
        };
        if let Some(sess) = self.edit.as_mut() {
            match sess.handle_key(ek) {
                Ok(Some(EscapeResult::DiscardedSession)) => {
                    self.edit = None;
                    self.drag_origin = None;
                    self.refresh_adapted(ws_id, wallpaper);
                    self.trace("edit_esc_discard", ws_id, wallpaper, trace);
                }
                Ok(_) => {
                    self.refresh_adapted(ws_id, wallpaper);
                    self.trace("edit_key", ws_id, wallpaper, trace);
                }
                Err(_) => {}
            }
        }
        true
    }

    pub(super) fn edit_bar_view(&self) -> Option<Element<'static, DesktopHostMsg>> {
        let sess = self.edit.as_ref()?;
        let dirty = sess.is_dirty();
        let staged_n = self.adapted.staged.len();
        let summary = format!(
            "整理桌面 · {}×{} 格 · 暂存 {}",
            self.metrics.cols, self.metrics.rows, staged_n
        );
        let bar = iced::widget::Row::new()
            .spacing(8.0)
            .align_y(Alignment::Center)
            .push(iced::widget::text(summary).size(13))
            .push(
                iced::widget::button(iced::widget::text("撤销").size(12))
                    .on_press(DesktopHostMsg::EditUndo),
            )
            .push(
                iced::widget::button(iced::widget::text("重做").size(12))
                    .on_press(DesktopHostMsg::EditRedo),
            )
            .push(
                iced::widget::button(iced::widget::text("取消").size(12))
                    .on_press(DesktopHostMsg::EditCancel),
            )
            .push(
                iced::widget::button(iced::widget::text("完成").size(12))
                    .on_press(DesktopHostMsg::EditCommit),
            );
        let pill = container(bar)
            .padding([6, 12])
            .style(move |_: &iced::Theme| container::Style {
                background: Some(iced::Color::from_rgba8(24, 30, 48, 0.94).into()),
                border: iced::Border {
                    color: if dirty {
                        iced::Color::from_rgb8(189, 158, 250)
                    } else {
                        iced::Color::from_rgba8(255, 255, 255, 0.2)
                    },
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..Default::default()
            });
        Some(
            container(pill)
                .width(Length::Fill)
                .padding([12, 0])
                .align_x(Alignment::Center)
                .into(),
        )
    }

    pub(super) fn trace(&self, action: &str, ws_id: usize, wallpaper: &str, enabled: bool) {
        if !enabled {
            return;
        }
        let suppressed = self
            .edit
            .as_ref()
            .map_or(0, |e| e.business_clicks_suppressed);
        eprintln!(
            "[ux-layout] {}",
            serde_json::json!({
                "action": action,
                "ws": ws_id,
                "wallpaper_key": desktop_layout::wallpaper_key_for(wallpaper),
                "cols": self.metrics.cols,
                "rows": self.metrics.rows,
                "editing": self.edit.is_some(),
                "revision": self.doc.revision,
                "visible": self.adapted.visible.len(),
                "staged": self.adapted.staged.len(),
                "suppressed_business_clicks": suppressed,
            })
        );
    }
}

fn resolve_layout_file_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("AUTO_DESKTOP_LAYOUT_FILE") {
        return Some(PathBuf::from(p));
    }
    if let Some(st) = std::env::var_os("AUTO_VM_STORAGE_FILE") {
        let p = PathBuf::from(st);
        if let Some(parent) = p.parent() {
            return Some(parent.join("desktop-layout.json"));
        }
    }
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|h| {
            PathBuf::from(h)
                .join(".config")
                .join("autoos")
                .join("desktop-layout.json")
        })
}

fn collect_legacy_inputs(
    user: &str,
    viewport: Size,
    scale: f32,
    metrics: GridMetrics,
    config: &DesktopConfig,
    registry: &[AppRegistryEntry],
    widgets: &[DashboardFace],
) -> LegacyInputs {
    let mut storage = BTreeMap::new();
    if let Some(path) = std::env::var_os("AUTO_VM_STORAGE_FILE").map(PathBuf::from) {
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(serde_json::Value::Object(map)) = serde_json::from_str(&raw) {
                for (k, v) in map {
                    if let Some(s) = v.as_str() {
                        storage.insert(k, s.to_string());
                    }
                }
            }
        }
    }
    let installed_apps: BTreeSet<String> = registry.iter().map(|e| e.id.clone()).collect();
    let widget_candidates = widgets
        .iter()
        .map(|w| LegacyWidgetCandidate {
            app_id: w.id.clone(),
            title: w.title.clone(),
            tab: w.tab.clone(),
            declared_span: w.span.parse::<usize>().ok(),
            installed: installed_apps.contains(&w.id),
        })
        .collect();
    LegacyInputs {
        user: user.to_string(),
        output_profile: format!(
            "{}x{}@{:.2}",
            viewport.width.round() as u32,
            viewport.height.round() as u32,
            scale
        ),
        cols: metrics.cols,
        rows: metrics.rows,
        wallpaper_slots: WallpaperSlots {
            dark: config.wallpaper_path_dark.clone(),
            light: config.wallpaper_path_light.clone(),
            active: config.wallpaper_path.clone(),
            dark_theme: config.dark_theme,
        },
        storage,
        installed_apps,
        widget_candidates,
        keep_legacy_order: false,
    }
}
