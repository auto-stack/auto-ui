//! PLAN-118 (UX-02): Host-side bridge connecting `ui::desktop_layout` to
//! `DesktopHostState` (unified grid rendering & hit-testing, transactional edit
//! session, live 6px-gated drag ghost, keyboard edit routing, App/Folder
//! showcases via Explorer Seam-B, staging/notice overlays, and `[ux-layout]`
//! trace lines).

use super::*;
use crate::ui::desktop_layout::{
    self, AdaptedGridView, DesktopLayoutDoc, DesktopObject, EditKey, EditSession, EscapeResult,
    FolderGrantStatus, FolderProxyError, GridInsets, GridMetrics, LayoutKey, LayoutStore,
    LegacyInputs, LegacyWidgetCandidate, LoadOutcome, ObjectConfig, ObjectKind, Placement,
    SpanBounds, WallpaperSlots, WriteFault,
};
use iced::keyboard::{key::Named, Event as KeyEvent, Key};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

#[derive(Debug, Clone)]
pub(super) struct DragVisualPreview {
    pub(super) object_id: String,
    pub(super) label: String,
    pub(super) cursor_x: f32,
    pub(super) cursor_y: f32,
    pub(super) target_col: usize,
    pub(super) target_row: usize,
    pub(super) span_w: usize,
    pub(super) span_h: usize,
    pub(super) has_conflict: bool,
    pub(super) feedback_us: u64,
}

pub(super) struct DesktopGridState {
    pub(super) doc: DesktopLayoutDoc,
    pub(super) store: Option<LayoutStore>,
    pub(super) edit: Option<EditSession>,
    pub(super) drag_origin: Option<(String, f32, f32, Instant)>,
    pub(super) drag_preview: Option<DragVisualPreview>,
    pub(super) metrics: GridMetrics,
    pub(super) insets: GridInsets,
    pub(super) adapted: AdaptedGridView,
    pub(super) notice: Option<String>,
    pub(super) user: String,
    pub(super) scale: f32,
    pub(super) active_ws: usize,
    pub(super) active_wallpaper: String,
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

        let mut doc = if let Some(st) = store.as_ref() {
            match st.load_or_recover() {
                LoadOutcome::Loaded(d) => d,
                LoadOutcome::RecoveredFromBackup { doc, reason, .. } => {
                    eprintln!("[ux-layout] recovered layout from .bak: {reason}");
                    notice = Some(format!("已从备份恢复桌面布局（{reason}）"));
                    doc
                }
                LoadOutcome::FallbackLegacy {
                    reason,
                    corrupt_backup,
                } => {
                    if let Some(cb) = corrupt_backup.as_ref() {
                        eprintln!(
                            "[ux-layout] layout corrupted (quarantined to {}), falling back to legacy ({reason})",
                            cb.display()
                        );
                        notice = Some(format!(
                            "桌面布局损坏已隔离至 {}，已降级到旧读路预演（未保存变更需手动确认）",
                            cb.file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("desktop-layout.json.corrupt.bak")
                        ));
                    }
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
                        if corrupt_backup.is_some() {
                            // Keep read-only preview on corrupt fallback without silently overwriting.
                            desktop_layout::preview_legacy_migration(&inputs).candidate_doc
                        } else {
                            match st.commit_legacy_migration_once(&inputs) {
                                Ok((migrated, _)) => migrated,
                                Err(err) => {
                                    eprintln!(
                                        "[ux-layout] legacy migration deferred ({reason}): {err:?}"
                                    );
                                    notice = Some(format!("旧布局迁移暂缓：{err:?}"));
                                    desktop_layout::preview_legacy_migration(&inputs).candidate_doc
                                }
                            }
                        }
                    } else {
                        seed_default_doc(&user, viewport, scale, metrics, config, registry)
                    }
                }
            }
        } else {
            seed_default_doc(&user, viewport, scale, metrics, config, registry)
        };

        // Ensure an active sheet exists for workspace 1 + current wallpaper so
        // `desktop_surface_snapshot` can always consume `self.grid` as the
        // single source of truth.
        let profile = format!(
            "{}x{}@{:.2}",
            metrics.viewport_w.round() as u32,
            metrics.viewport_h.round() as u32,
            scale
        );
        let default_key = LayoutKey::new(&user, 1, &profile, "");
        let active_key = LayoutKey::new(&user, 1, &profile, &config.wallpaper_path);
        if doc.sheets.is_empty() && !doc.objects.is_empty() {
            doc.ensure_sheet(&default_key, None);
        }
        doc.ensure_sheet(&active_key, Some(&default_key));

        let mut state = Self {
            doc,
            store,
            edit: None,
            drag_origin: None,
            drag_preview: None,
            metrics,
            insets,
            adapted: AdaptedGridView::default(),
            notice,
            user,
            scale,
            active_ws: 1,
            active_wallpaper: config.wallpaper_path.clone(),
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
            drag_preview: None,
            metrics,
            insets,
            adapted: AdaptedGridView::default(),
            notice: None,
            user: "test".to_string(),
            scale: 1.0,
            active_ws: 1,
            active_wallpaper: String::new(),
        }
    }

    pub(super) fn is_editing(&self) -> bool {
        self.edit.is_some()
    }

    pub(super) fn has_active_drag(&self) -> bool {
        self.drag_origin.is_some()
    }

    pub(super) fn active_doc(&self) -> &DesktopLayoutDoc {
        self.edit.as_ref().map_or(&self.doc, |e| &e.draft)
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

    /// Synchronize grid context when workspace, wallpaper, or output changes.
    /// Ensures single-time sheet inheritance without overwriting sibling keys.
    pub(super) fn sync_context(&mut self, ws_id: usize, wallpaper: &str, trace: bool) {
        self.active_ws = ws_id;
        self.active_wallpaper = wallpaper.to_string();
        let key = self.active_key(ws_id, wallpaper);
        let fallback = self.find_best_fallback_key(ws_id, wallpaper);
        if self.edit.is_none() {
            self.doc.ensure_sheet(&key, fallback.as_ref());
        }
        self.refresh_adapted(ws_id, wallpaper);
        self.trace("context_sync", ws_id, wallpaper, trace);
    }

    fn find_best_fallback_key(&self, ws_id: usize, wallpaper: &str) -> Option<LayoutKey> {
        let profile = self.output_profile();
        // 1. Same workspace, default wallpaper on current output profile.
        let same_ws_default = LayoutKey::new(&self.user, ws_id, &profile, "");
        if self.doc.sheets.contains_key(&same_ws_default.encode()) {
            return Some(same_ws_default);
        }
        // 2. Workspace 1, same wallpaper on current output profile.
        let ws1_same_wp = LayoutKey::new(&self.user, 1, &profile, wallpaper);
        if self.doc.sheets.contains_key(&ws1_same_wp.encode()) {
            return Some(ws1_same_wp);
        }
        // 3. Workspace 1, default wallpaper on current output profile.
        let ws1_default = LayoutKey::new(&self.user, 1, &profile, "");
        if self.doc.sheets.contains_key(&ws1_default.encode()) {
            return Some(ws1_default);
        }
        // 4. Any existing sheet from another output profile (e.g. after monitor
        //    switch or window resize): prefer same (ws_id, wallpaper_key), then
        //    same wallpaper_key, then default wallpaper, then any decoded sheet.
        let wp_key = desktop_layout::wallpaper_key_for(wallpaper);
        let decoded: Vec<LayoutKey> = self
            .doc
            .sheets
            .keys()
            .filter_map(|encoded| LayoutKey::decode(encoded))
            .collect();
        decoded
            .iter()
            .find(|k| k.workspace_id == ws_id && k.wallpaper_key == wp_key)
            .or_else(|| decoded.iter().find(|k| k.wallpaper_key == wp_key))
            .or_else(|| decoded.iter().find(|k| k.wallpaper_key == "default"))
            .or_else(|| decoded.first())
            .cloned()
    }

    pub(super) fn sync_viewport(
        &mut self,
        viewport: Size,
        scale: f32,
        ws_id: usize,
        wallpaper: &str,
    ) {
        self.sync_dock_insets(
            viewport,
            scale,
            self.insets.bar_top,
            self.insets.bar_bottom,
            self.insets.bar_left,
            self.insets.bar_right,
            ws_id,
            wallpaper,
        );
    }

    pub(super) fn sync_variant_insets(
        &mut self,
        viewport: Size,
        scale: f32,
        bar_top: f32,
        bar_bottom: f32,
        ws_id: usize,
        wallpaper: &str,
    ) {
        self.sync_dock_insets(
            viewport,
            scale,
            bar_top,
            bar_bottom,
            0.0,
            0.0,
            ws_id,
            wallpaper,
        );
    }

    pub(super) fn sync_dock_insets(
        &mut self,
        viewport: Size,
        scale: f32,
        bar_top: f32,
        bar_bottom: f32,
        bar_left: f32,
        bar_right: f32,
        ws_id: usize,
        wallpaper: &str,
    ) {
        self.scale = scale;
        self.active_ws = ws_id;
        self.active_wallpaper = wallpaper.to_string();
        let insets = GridInsets {
            bar_top,
            bar_bottom,
            bar_left,
            bar_right,
            ..Default::default()
        };
        self.insets = insets;
        self.metrics = GridMetrics::compute(viewport.width, viewport.height, insets);
        if let Some(sess) = self.edit.as_mut() {
            sess.cols = self.metrics.cols;
            sess.rows = self.metrics.rows;
        }
        self.refresh_adapted(ws_id, wallpaper);
    }

    pub(super) fn refresh_adapted(&mut self, ws_id: usize, wallpaper: &str) {
        self.active_ws = ws_id;
        self.active_wallpaper = wallpaper.to_string();
        let key = self.active_key(ws_id, wallpaper).encode();
        let active_doc = self.active_doc();
        let sheet = active_doc.sheets.get(&key).or_else(|| {
            // Read-only fallback to same wallpaper / default sheet across output
            // profiles without mutating persisted data.
            let wp_key = desktop_layout::wallpaper_key_for(wallpaper);
            active_doc
                .sheets
                .iter()
                .find(|(k, _)| k.ends_with(&format!("|{wp_key}")))
                .or_else(|| {
                    active_doc
                        .sheets
                        .iter()
                        .find(|(k, _)| k.ends_with("|default"))
                })
                .or_else(|| active_doc.sheets.iter().next())
                .map(|(_, s)| s)
        });
        if let Some(sheet) = sheet {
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
        let fallback = self.find_best_fallback_key(ws_id, wallpaper);
        // R2-01: Keep `self.doc` immutable until explicit commit so `Esc` /
        // `cancel_edit` has strictly zero side effects on persisted sheets.
        let mut draft = self.doc.clone();
        draft.ensure_sheet(&key, fallback.as_ref());
        let encoded = key.encode();
        self.edit = Some(EditSession::start_with_draft(
            &self.doc,
            draft,
            encoded,
            self.metrics.cols,
            self.metrics.rows,
        ));
        self.drag_preview = None;
        self.refresh_adapted(ws_id, wallpaper);
        self.trace("edit_enter", ws_id, wallpaper, trace);
    }

    pub(super) fn commit_edit(&mut self, ws_id: usize, wallpaper: &str, trace: bool) {
        let Some(sess) = self.edit.take() else {
            return;
        };
        if let Some(candidate) = sess.finish() {
            self.persist_candidate(candidate);
        }
        self.drag_origin = None;
        self.drag_preview = None;
        self.refresh_adapted(ws_id, wallpaper);
        self.trace("edit_commit", ws_id, wallpaper, trace);
    }

    fn persist_candidate(&mut self, candidate: DesktopLayoutDoc) {
        if let Some(store) = self.store.as_ref() {
            match store.save_checked(&self.doc, &candidate, WriteFault::None) {
                Ok(saved) => {
                    self.doc = saved;
                    self.notice = None;
                }
                Err(err) => {
                    eprintln!("[ux-layout] save failed: {err:?}");
                    self.notice = Some(format!("桌面布局保存失败（未覆盖）：{err:?}"));
                }
            }
        } else {
            self.doc = candidate;
        }
    }

    pub(super) fn cancel_edit(&mut self, ws_id: usize, wallpaper: &str, trace: bool) {
        if self.edit.take().is_some() {
            self.drag_origin = None;
            self.drag_preview = None;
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
        self.drag_preview = None;
        if let Some(sess) = self.edit.as_mut() {
            sess.on_focus_loss();
        }
    }

    pub(super) fn record_suppressed_business_click(
        &mut self,
        id: &str,
        ws_id: usize,
        wallpaper: &str,
        trace: bool,
    ) {
        if let Some(sess) = self.edit.as_mut() {
            let _ = sess.attempt_business_activate(id);
            self.trace("edit_freeze_activate", ws_id, wallpaper, trace);
        }
    }

    /// Remove a shortcut reference from the desktop layout (never uninstalls
    /// the app and never double-writes legacy `desktop-storage.json`).
    pub(super) fn remove_shortcut_reference(
        &mut self,
        app_id: &str,
        ws_id: usize,
        wallpaper: &str,
        trace: bool,
    ) {
        let oid = if self.active_doc().objects.contains_key(app_id) {
            app_id.to_string()
        } else {
            format!("shortcut:{app_id}")
        };
        if let Some(sess) = self.edit.as_mut() {
            sess.select_single(&oid);
            let _ = sess.remove_selected();
            self.refresh_adapted(ws_id, wallpaper);
            self.trace("edit_remove_ref", ws_id, wallpaper, trace);
            return;
        }
        let mut cand = self.doc.clone();
        let key = self.active_key(ws_id, wallpaper).encode();
        cand.remove_object_from_sheet(&key, &oid);
        if !cand.hidden_ids.iter().any(|h| h == app_id) {
            cand.hidden_ids.push(app_id.to_string());
        }
        self.persist_candidate(cand);
        self.refresh_adapted(ws_id, wallpaper);
        self.trace("remove_shortcut_ref", ws_id, wallpaper, trace);
    }

    /// Restore hidden shortcut references into `desktop-layout.json` (never
    /// double-writes legacy `desktop-storage.json`).
    pub(super) fn reset_hidden_shortcuts(
        &mut self,
        registry: &[AppRegistryEntry],
        ws_id: usize,
        wallpaper: &str,
        trace: bool,
    ) {
        let mut cand = self.doc.clone();
        let restore_ids: Vec<String> = std::mem::take(&mut cand.hidden_ids);
        let key = self.active_key(ws_id, wallpaper);
        let fallback = self.find_best_fallback_key(ws_id, wallpaper);
        cand.ensure_sheet(&key, fallback.as_ref());
        let encoded = key.encode();
        for app_id in restore_ids {
            let oid = format!("shortcut:{app_id}");
            if !cand.objects.contains_key(&oid) {
                let title = registry
                    .iter()
                    .find(|e| e.id == app_id)
                    .map(|e| e.display_title().to_string())
                    .unwrap_or_else(|| app_id.clone());
                cand.objects.insert(
                    oid.clone(),
                    DesktopObject {
                        id: oid.clone(),
                        kind: ObjectKind::Shortcut,
                        source_ref: app_id.clone(),
                        instance_id: format!("restored-{app_id}"),
                        config: ObjectConfig {
                            title,
                            bounds: SpanBounds::shortcut(),
                            ..Default::default()
                        },
                        grant_ref: None,
                        all_workspaces: false,
                    },
                );
            }
            if let Some(sheet) = cand.sheets.get_mut(&encoded) {
                if sheet.find(&oid).is_none() {
                    let cols = self.metrics.cols.max(1);
                    let rows = self.metrics.rows.max(1);
                    let mut placed_pos = None;
                    'search: for c in 0..cols {
                        for r in 0..rows {
                            let occupied = sheet.placements.iter().any(|p| {
                                c >= p.col && c < p.col + p.w && r >= p.row && r < p.row + p.h
                            });
                            if !occupied {
                                placed_pos = Some((c, r));
                                break 'search;
                            }
                        }
                    }
                    let (c, r) = placed_pos.unwrap_or((cols, 0));
                    sheet.placements.push(Placement {
                        object_id: oid,
                        col: c,
                        row: r,
                        w: 1,
                        h: 1,
                        locked: false,
                        collapsed: false,
                    });
                }
            }
        }
        self.persist_candidate(cand);
        self.refresh_adapted(ws_id, wallpaper);
        self.trace("reset_hidden_shortcuts", ws_id, wallpaper, trace);
    }

    pub(super) fn create_app_showcase_live(
        &mut self,
        title: &str,
        members: Vec<String>,
        col: usize,
        row: usize,
        w: usize,
        h: usize,
        ws_id: usize,
        wallpaper: &str,
        trace: bool,
    ) -> Option<String> {
        let was_editing = self.edit.is_some();
        if !was_editing {
            self.enter_edit(ws_id, wallpaper, trace);
        }
        let sc_id = format!("showcase:{}", title.to_ascii_lowercase().replace(' ', "-"));
        let ok = self
            .edit
            .as_mut()
            .map(|s| {
                s.create_app_showcase(sc_id.clone(), title.to_string(), col, row, w, h, members)
                    .is_ok()
            })
            .unwrap_or(false);
        if !was_editing {
            self.commit_edit(ws_id, wallpaper, trace);
        } else {
            self.refresh_adapted(ws_id, wallpaper);
            self.trace("showcase_create", ws_id, wallpaper, trace);
        }
        ok.then_some(sc_id)
    }

    pub(super) fn dissolve_showcase_live(
        &mut self,
        showcase_id: &str,
        ws_id: usize,
        wallpaper: &str,
        trace: bool,
    ) -> bool {
        let was_editing = self.edit.is_some();
        if !was_editing {
            self.enter_edit(ws_id, wallpaper, trace);
        }
        let ok = self
            .edit
            .as_mut()
            .map(|s| s.commit_dissolve(showcase_id).is_ok())
            .unwrap_or(false);
        if !was_editing {
            self.commit_edit(ws_id, wallpaper, trace);
        } else {
            self.refresh_adapted(ws_id, wallpaper);
            self.trace("showcase_dissolve", ws_id, wallpaper, trace);
        }
        ok
    }

    pub(super) fn attach_folder_showcase_live(
        &mut self,
        grant_id: &str,
        dir: &Path,
        desktop_dir: &Path,
        display_name: &str,
        col: usize,
        row: usize,
        w: usize,
        h: usize,
        ws_id: usize,
        wallpaper: &str,
        trace: bool,
    ) -> Result<String, FolderProxyError> {
        let mut grant =
            desktop_layout::authorize_folder_grant(grant_id.to_string(), dir, desktop_dir)?;
        if !display_name.is_empty() {
            grant.display_name = display_name.to_string();
        }
        let mut cand = self.doc.clone();
        cand.folder_grants.insert(grant.grant_id.clone(), grant);
        let oid = format!("folder:{grant_id}");
        cand.objects.insert(
            oid.clone(),
            DesktopObject {
                id: oid.clone(),
                kind: ObjectKind::FolderShowcase,
                source_ref: dir.to_string_lossy().to_string(),
                instance_id: format!("inst-{oid}"),
                config: ObjectConfig {
                    title: display_name.to_string(),
                    bounds: SpanBounds::folder_showcase(),
                    ..Default::default()
                },
                grant_ref: Some(grant_id.to_string()),
                all_workspaces: false,
            },
        );
        let key = self.active_key(ws_id, wallpaper);
        let fallback = self.find_best_fallback_key(ws_id, wallpaper);
        cand.ensure_sheet(&key, fallback.as_ref());
        if let Some(sheet) = cand.sheets.get_mut(&key.encode()) {
            sheet.placements.push(Placement {
                object_id: oid.clone(),
                col,
                row,
                w: w.clamp(4, 8),
                h: h.clamp(2, 4),
                locked: false,
                collapsed: false,
            });
        }
        self.persist_candidate(cand);
        self.refresh_adapted(ws_id, wallpaper);
        self.trace("folder_showcase_attach", ws_id, wallpaper, trace);
        Ok(oid)
    }

    pub(super) fn revoke_folder_grant_live(
        &mut self,
        grant_id: &str,
        ws_id: usize,
        wallpaper: &str,
        trace: bool,
    ) -> bool {
        let mut cand = self.doc.clone();
        let Some(grant) = cand.folder_grants.get_mut(grant_id) else {
            return false;
        };
        desktop_layout::revoke_folder_grant(grant);
        self.persist_candidate(cand);
        self.refresh_adapted(ws_id, wallpaper);
        self.trace("folder_showcase_revoke", ws_id, wallpaper, trace);
        true
    }

    pub(super) fn begin_drag(&mut self, id: String, x: f32, y: f32) {
        self.drag_origin = Some((id.clone(), x, y, Instant::now()));
        self.drag_preview = None;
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

    /// Real-time pointer move handler for 6px-gated drag ghost and conflict
    /// highlight (F-02). Runs purely in memory — zero disk I/O or thumbnail
    /// reads on the input thread.
    pub(super) fn update_drag_pointer(
        &mut self,
        x: f32,
        y: f32,
        ws_id: usize,
        wallpaper: &str,
        trace: bool,
    ) -> bool {
        let Some((ref orig_id, sx, sy, started)) = self.drag_origin else {
            return false;
        };
        if !desktop_layout::drag_exceeds_threshold(sx, sy, x, y) {
            self.drag_preview = None;
            return false;
        }
        let Some(sess) = self.edit.as_mut() else {
            return false;
        };
        let oid = if sess.draft.objects.contains_key(orig_id) {
            orig_id.clone()
        } else {
            format!("shortcut:{orig_id}")
        };
        let Some((tc, tr)) = self.metrics.hit_cell_logical(x, y) else {
            return false;
        };
        let Some((p_col, p_row, p_w, p_h, label)) = sess
            .draft
            .sheets
            .get(&sess.sheet_key)
            .and_then(|s| s.find(&oid))
            .map(|p| {
                let lbl = sess
                    .draft
                    .objects
                    .get(&oid)
                    .map(|o| o.config.title.clone())
                    .unwrap_or_else(|| oid.clone());
                (p.col, p.row, p.w, p.h, lbl)
            })
        else {
            return false;
        };
        let dc = tc as isize - p_col as isize;
        let dr = tr as isize - p_row as isize;
        let active = sess.update_drag(x, y, dc, dr);
        if !active {
            return false;
        }
        let has_conflict = sess
            .gesture
            .as_ref()
            .map(|d| !d.conflicts.is_empty())
            .unwrap_or(false);
        let first_cross = self.drag_preview.is_none();
        let feedback_us = started.elapsed().as_micros() as u64;
        self.drag_preview = Some(DragVisualPreview {
            object_id: oid,
            label,
            cursor_x: x,
            cursor_y: y,
            target_col: tc,
            target_row: tr,
            span_w: p_w,
            span_h: p_h,
            has_conflict,
            feedback_us,
        });
        if first_cross {
            self.trace("edit_drag_ghost", ws_id, wallpaper, trace);
        }
        true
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
        let Some((orig_id, sx, sy, _)) = self.drag_origin.take() else {
            self.drag_preview = None;
            return false;
        };
        self.drag_preview = None;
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
                    self.drag_preview = None;
                    self.refresh_adapted(ws_id, wallpaper);
                    self.trace("edit_esc_discard", ws_id, wallpaper, trace);
                }
                Ok(Some(EscapeResult::CancelledGesture)) => {
                    self.drag_origin = None;
                    self.drag_preview = None;
                    self.refresh_adapted(ws_id, wallpaper);
                    self.trace("edit_esc_gesture", ws_id, wallpaper, trace);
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

    /// Resolve migrated widget span & inclusion from `self.grid` so Dashboard
    /// respects `shell.dashboard.enabled` (explicit empty vs missing) and
    /// `shell.dashboard.span.<app>` (`1/2 -> 2`, `3 -> 3`).
    pub(super) fn migrated_widget_spans(&self) -> Option<BTreeMap<String, usize>> {
        let doc = self.active_doc();
        if !doc.migrated_from_legacy {
            return None;
        }
        let mut out = BTreeMap::new();
        for p in &self.adapted.visible {
            if let Some(obj) = doc.objects.get(&p.object_id) {
                if obj.kind == ObjectKind::Widget {
                    out.insert(obj.source_ref.clone(), p.w.clamp(2, 3));
                }
            }
        }
        Some(out)
    }

    /// Build `DesktopSurfaceSnapshot` icons & cells directly from `self.grid`
    /// (`self.adapted.visible` + `self.active_doc()`) so the live desktop shell
    /// consumes `desktop-layout.json` as its single source of truth (F-01).
    pub(super) fn build_surface_cells(
        &self,
        registry: &[AppRegistryEntry],
    ) -> (
        Vec<DesktopIconEntry>,
        Vec<DesktopCellEntry>,
        Vec<String>,
        Vec<String>,
        Vec<String>,
        String,
        String,
    ) {
        const SHELL_GRID_COLS: usize = 8;
        let doc = self.active_doc();
        let entry = |id: &str| registry.iter().find(|e| e.id == id);

        let mut placed_shortcuts: Vec<(usize, usize, String, String)> = Vec::new();
        let mut icons: Vec<DesktopIconEntry> = Vec::new();

        for p in &self.adapted.visible {
            let Some(obj) = doc.objects.get(&p.object_id) else {
                continue;
            };
            if obj.kind != ObjectKind::Shortcut {
                continue;
            }
            let app_id = obj.source_ref.clone();
            let reg = entry(&app_id);
            let icon = reg
                .map(|e| e.icon.clone())
                .unwrap_or_else(|| "app-window".to_string());
            let label = if obj.config.missing_app {
                format!("{} (缺失)", obj.config.title)
            } else {
                reg.map(|e| e.display_title().to_string())
                    .unwrap_or_else(|| obj.config.title.clone())
            };
            icons.push(DesktopIconEntry {
                id: app_id.clone(),
                icon: icon.clone(),
                label: label.clone(),
                src: if self.is_editing() {
                    "editing".to_string()
                } else {
                    "grid".to_string()
                },
                color: badge_color_for(&app_id).to_string(),
            });
            // Columns 0..8 render in `desktop.at`'s 8-col cell grid; columns
            // >= 8 render in the host unified grid layer (`desktop_objects_view`)
            // at exact `GridMetrics::physical_rect` coordinates.
            if p.col < SHELL_GRID_COLS {
                placed_shortcuts.push((p.col, p.row, app_id, label));
            }
        }

        placed_shortcuts.sort_by_key(|&(c, r, _, _)| (r, c));
        let mut cells = Vec::new();
        let mut ids = Vec::new();
        let mut cs = Vec::new();
        let mut rs = Vec::new();
        let mut cursor = 0usize;
        let src_tag = if self.is_editing() { "editing" } else { "grid" };

        for (c, r, app_id, label) in placed_shortcuts {
            let linear = r * SHELL_GRID_COLS + c;
            while cursor < linear {
                cells.push(DesktopCellEntry {
                    spacer: true,
                    c: cursor % SHELL_GRID_COLS,
                    r: cursor / SHELL_GRID_COLS,
                    ..Default::default()
                });
                ids.push(String::new());
                cs.push((cursor % SHELL_GRID_COLS).to_string());
                rs.push((cursor / SHELL_GRID_COLS).to_string());
                cursor += 1;
            }
            let reg = entry(&app_id);
            let icon = reg
                .map(|e| e.icon.clone())
                .unwrap_or_else(|| "app-window".to_string());
            cells.push(DesktopCellEntry {
                spacer: false,
                id: app_id.clone(),
                full: icon.starts_with("iconfile:"),
                icon,
                label,
                src: src_tag.to_string(),
                color: badge_color_for(&app_id).to_string(),
                c,
                r,
            });
            ids.push(app_id);
            cs.push(c.to_string());
            rs.push(r.to_string());
            cursor = linear + 1;
        }

        let hidden_csv = doc.hidden_ids.join(",");
        let grid_fp = format!(
            "rev={}:edit={}:ws={}:wp={}:vis={}:stg={}",
            doc.revision,
            self.is_editing() as u8,
            self.active_ws,
            desktop_layout::wallpaper_key_for(&self.active_wallpaper),
            self.adapted.visible.len(),
            self.adapted.staged.len(),
        );
        (icons, cells, ids, cs, rs, hidden_csv, grid_fp)
    }

    /// Render live multi-span objects (`AppShowcase`, `FolderShowcase` via
    /// Explorer Seam-B) and overflow (`col >= 8`) shortcuts at exact centered
    /// `GridMetrics::physical_rect` coordinates (F-01 / F-03).
    pub(super) fn desktop_objects_view(
        &self,
        _registry: &[AppRegistryEntry],
        dark: bool,
    ) -> Option<Element<'static, DesktopHostMsg>> {
        let doc = self.active_doc();
        let scale = self.scale.max(0.5);
        let mut children: Vec<Element<'static, DesktopHostMsg>> = Vec::new();

        for p in &self.adapted.visible {
            let Some(obj) = doc.objects.get(&p.object_id) else {
                continue;
            };
            let should_render_here = match obj.kind {
                ObjectKind::AppShowcase | ObjectKind::FolderShowcase => true,
                ObjectKind::Shortcut => p.col >= 8,
                ObjectKind::Widget => false,
            };
            if !should_render_here {
                continue;
            }
            let phys = self.metrics.physical_rect(p.col, p.row, p.w, p.h, scale);
            let lx = phys.left as f32 / scale;
            let ly = phys.top as f32 / scale;
            let lw = ((phys.right - phys.left) as f32 / scale).max(1.0);
            let lh = ((phys.bottom - phys.top) as f32 / scale).max(1.0);
            let sheet_placement = doc
                .sheets
                .get(&self.active_key(self.active_ws, &self.active_wallpaper).encode())
                .and_then(|s| s.find(&p.object_id));
            let is_locked = sheet_placement.map_or(false, |sp| sp.locked);
            let is_collapsed = sheet_placement.map_or(false, |sp| sp.collapsed);

            let card_bg = if dark {
                iced::Color::from_rgba8(24, 30, 48, 0.88)
            } else {
                iced::Color::from_rgba8(248, 250, 252, 0.90)
            };
            let border_col = if is_locked {
                iced::Color::from_rgb8(245, 158, 11)
            } else if dark {
                iced::Color::from_rgba8(255, 255, 255, 0.16)
            } else {
                iced::Color::from_rgba8(15, 23, 42, 0.16)
            };

            let body: Element<'static, DesktopHostMsg> = match obj.kind {
                ObjectKind::AppShowcase => {
                    let title = obj.config.title.clone();
                    let count = obj.config.members.len();
                    let mut col_w = iced::widget::Column::new().spacing(4.0).push(
                        iced::widget::text(format!("{title} ({count})")).size(13),
                    );
                    if !is_collapsed {
                        for member in obj.config.members.iter().take(6) {
                            col_w = col_w.push(iced::widget::text(member.clone()).size(11));
                        }
                    }
                    col_w.into()
                }
                ObjectKind::FolderShowcase => {
                    let view = obj
                        .grant_ref
                        .as_deref()
                        .and_then(|gid| doc.folder_grants.get(gid))
                        .map(|g| {
                            let mut g_clone = g.clone();
                            desktop_layout::read_folder_showcase(&mut g_clone, 2)
                        });
                    match view {
                        Some(fv) if fv.status == FolderGrantStatus::Active => {
                            let mut col_w = iced::widget::Column::new().spacing(3.0).push(
                                iced::widget::text(format!("📁 {}", fv.display_name)).size(13),
                            );
                            if !is_collapsed {
                                for ent in fv.entries.iter().take(6) {
                                    let icon_tag = desktop_layout::explorer_icon_for(
                                        ent.is_dir,
                                        ent.ext.as_str(),
                                    );
                                    let sz = if ent.is_dir {
                                        String::new()
                                    } else {
                                        format!(
                                            " · {}",
                                            desktop_layout::explorer_format_size(ent.size_bytes)
                                        )
                                    };
                                    col_w = col_w.push(
                                        iced::widget::text(format!("[{icon_tag}] {}{sz}", ent.name))
                                            .size(11),
                                    );
                                }
                            }
                            col_w.into()
                        }
                        Some(fv) => iced::widget::Column::new()
                            .spacing(4.0)
                            .push(iced::widget::text(format!("📁 {}", fv.display_name)).size(13))
                            .push(iced::widget::text(fv.message).size(11))
                            .into(),
                        None => iced::widget::text("资料橱窗未授权").size(12).into(),
                    }
                }
                ObjectKind::Shortcut => iced::widget::Column::new()
                    .align_x(Alignment::Center)
                    .push(iced::widget::text(obj.config.title.clone()).size(11))
                    .into(),
                ObjectKind::Widget => iced::widget::Space::new().into(),
            };

            let tile = container(body)
                .width(Length::Fixed(lw))
                .height(Length::Fixed(lh))
                .padding(8)
                .style(move |_: &iced::Theme| container::Style {
                    background: Some(card_bg.into()),
                    border: iced::Border {
                        color: border_col,
                        width: 1.0,
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                });

            let positioned = container(tile)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: ly.max(0.0),
                    left: lx.max(0.0),
                    right: 0.0,
                    bottom: 0.0,
                });
            children.push(positioned.into());
        }

        if children.is_empty() {
            None
        } else {
            Some(
                Stack::with_children(children)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into(),
            )
        }
    }

    /// Render edit bar, live 6px-gated drag ghost + conflict highlight, staging
    /// summary, and recovery/error notices (F-01 / F-02 / F-04).
    pub(super) fn overlay_view(&self) -> Option<Element<'static, DesktopHostMsg>> {
        let mut layers: Vec<Element<'static, DesktopHostMsg>> = Vec::new();
        let scale = self.scale.max(0.5);

        // 1. Live drag target highlight + ghost (driven by PointerMoved).
        if let Some(preview) = self.drag_preview.as_ref() {
            let phys = self.metrics.physical_rect(
                preview.target_col,
                preview.target_row,
                preview.span_w,
                preview.span_h,
                scale,
            );
            let tx = phys.left as f32 / scale;
            let ty = phys.top as f32 / scale;
            let tw = ((phys.right - phys.left) as f32 / scale).max(1.0);
            let th = ((phys.bottom - phys.top) as f32 / scale).max(1.0);
            let conflict = preview.has_conflict;
            let target_box = container(iced::widget::Space::new())
                .width(Length::Fixed(tw))
                .height(Length::Fixed(th))
                .style(move |_: &iced::Theme| container::Style {
                    background: Some(
                        if conflict {
                            iced::Color::from_rgba8(239, 68, 68, 0.25)
                        } else {
                            iced::Color::from_rgba8(59, 130, 246, 0.22)
                        }
                        .into(),
                    ),
                    border: iced::Border {
                        color: if conflict {
                            iced::Color::from_rgb8(239, 68, 68)
                        } else {
                            iced::Color::from_rgb8(96, 165, 250)
                        },
                        width: 2.0,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                });
            layers.push(
                container(target_box)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(iced::Padding {
                        top: ty.max(0.0),
                        left: tx.max(0.0),
                        right: 0.0,
                        bottom: 0.0,
                    })
                    .into(),
            );

            let ghost_label = preview.label.clone();
            let ghost = container(iced::widget::text(ghost_label).size(12))
                .padding([4, 8])
                .style(move |_: &iced::Theme| container::Style {
                    background: Some(iced::Color::from_rgba8(15, 23, 42, 0.85).into()),
                    border: iced::Border {
                        color: iced::Color::from_rgba8(255, 255, 255, 0.35),
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                });
            layers.push(
                container(ghost)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(iced::Padding {
                        top: (preview.cursor_y - 16.0).max(0.0),
                        left: (preview.cursor_x + 10.0).max(0.0),
                        right: 0.0,
                        bottom: 0.0,
                    })
                    .into(),
            );
        }

        // 2. Top-center floating edit bar + staging indicator.
        if let Some(bar) = self.edit_bar_view() {
            layers.push(bar);
        }

        // 3. Recovery / save-failure / fallback notice banner.
        if let Some(msg) = self.notice.as_ref() {
            let banner_text = msg.clone();
            let pill = container(iced::widget::text(banner_text).size(12))
                .padding([6, 12])
                .style(|_: &iced::Theme| container::Style {
                    background: Some(iced::Color::from_rgba8(120, 53, 15, 0.92).into()),
                    border: iced::Border {
                        color: iced::Color::from_rgb8(245, 158, 11),
                        width: 1.0,
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                });
            layers.push(
                container(pill)
                    .width(Length::Fill)
                    .padding(iced::Padding {
                        top: if self.is_editing() { 56.0 } else { 12.0 },
                        left: 0.0,
                        right: 0.0,
                        bottom: 0.0,
                    })
                    .align_x(Alignment::Center)
                    .into(),
            );
        }

        if layers.is_empty() {
            None
        } else {
            Some(
                Stack::with_children(layers)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into(),
            )
        }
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
                "drag_ghost": self.drag_preview.is_some(),
                "notice": self.notice.is_some(),
            })
        );
    }
}

fn seed_default_doc(
    user: &str,
    viewport: Size,
    scale: f32,
    metrics: GridMetrics,
    config: &DesktopConfig,
    registry: &[AppRegistryEntry],
) -> DesktopLayoutDoc {
    let mut doc = DesktopLayoutDoc::default();
    doc.wallpaper_slots = WallpaperSlots {
        dark: config.wallpaper_path_dark.clone(),
        light: config.wallpaper_path_light.clone(),
        active: config.wallpaper_path.clone(),
        dark_theme: config.dark_theme,
    };
    let profile = format!(
        "{}x{}@{:.2}",
        viewport.width.round() as u32,
        viewport.height.round() as u32,
        scale
    );
    let key = LayoutKey::new(user, 1, &profile, &config.wallpaper_path);
    doc.ensure_sheet(&key, None);
    let encoded = key.encode();
    // Keep at most 7 icons per column on initial seed so bottom icons always
    // retain generous clearance above the 56px taskbar (never clipped).
    let rows = metrics.rows.min(7).max(1);
    let mut ids: Vec<String> = crate::ui::desktop_config::DEFAULT_DESKTOP_ICONS
        .iter()
        .map(|s| (*s).to_string())
        .filter(|id| registry.is_empty() || registry.iter().any(|e| e.id == *id))
        .collect();
    if ids.is_empty() {
        ids = registry.iter().take(8).map(|e| e.id.clone()).collect();
    }
    for (idx, app_id) in ids.into_iter().enumerate() {
        let oid = format!("shortcut:{app_id}");
        let title = registry
            .iter()
            .find(|e| e.id == app_id)
            .map(|e| e.display_title().to_string())
            .unwrap_or_else(|| app_id.clone());
        doc.objects.insert(
            oid.clone(),
            DesktopObject {
                id: oid.clone(),
                kind: ObjectKind::Shortcut,
                source_ref: app_id.clone(),
                instance_id: format!("seed-{app_id}"),
                config: ObjectConfig {
                    title,
                    bounds: SpanBounds::shortcut(),
                    ..Default::default()
                },
                grant_ref: None,
                all_workspaces: false,
            },
        );
        if let Some(sheet) = doc.sheets.get_mut(&encoded) {
            sheet.placements.push(Placement {
                object_id: oid,
                col: idx / rows,
                row: idx % rows,
                w: 1,
                h: 1,
                locked: false,
                collapsed: false,
            });
        }
    }
    doc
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
