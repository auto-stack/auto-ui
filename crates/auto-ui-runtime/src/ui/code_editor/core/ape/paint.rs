//! Viewport paint bridge. The worker owns its non-Send parser sessions, the
//! UI owns the buffer and only accepts replies for the requested viewport.
use super::super::{ape_parser, fold::FoldRegion, rope::RopeSnapshot};
use super::*;
use std::sync::Weak;

#[derive(Clone, Copy, PartialEq, Eq)]
struct FrameKey {
    instance: u64,
    revision: u64,
    catalog: u64,
    start: usize,
    end: usize,
}

struct Paint {
    source: &'static str,
    plugin_id: String,
    highlight: Arc<Highlight>,
    folds: Option<Vec<FoldRegion>>,
    incremental: bool,
}

#[derive(Default)]
pub(in crate::ui::code_editor::core) struct PaintSlot {
    owner: Arc<()>,
    pending: Option<(FrameKey, Receiver<Option<Paint>>)>,
    completed: Option<FrameKey>,
    visible: Option<Paint>,
    painted_runs: usize,
}

impl PaintSlot {
    pub(in crate::ui::code_editor::core) fn active(&self) -> bool {
        self.pending.is_some() || self.completed.is_some()
    }
}

struct Work {
    key: FrameKey,
    lang: String,
    snapshot: RopeSnapshot,
    store: PackageStore,
    catalog: Catalog,
    owner: Weak<()>,
    reply: mpsc::Sender<Option<Paint>>,
}

/// Preserve CRLF and actual byte offsets. Never collect the entire rope into
/// a vector of lines to return a viewport; a single line can itself be huge.
pub(in crate::ui::code_editor::core) fn viewport_text(
    doc: &RopeSnapshot,
    start: usize,
    end: usize,
) -> Option<(usize, String)> {
    let total = doc.line_count();
    if start >= total || end <= start {
        return None;
    }
    let end = end.min(total);
    let first = doc.line_start_byte(start);
    let last = doc.line_end_byte(end - 1);
    if doc.len_bytes() > ape_parser::MAX_APG_INCREMENTAL_BYTES
        && (end - start > auto_ape::MAX_VIEWPORT_LINES
            || last - first > auto_ape::MAX_VIEWPORT_BYTES)
    {
        return None;
    }
    let mut text = doc.slice_bytes(first, last).into_owned();
    if end < total && text.ends_with('\r') {
        text.pop();
    }
    Some((first, text))
}

impl Work {
    fn prepare(&self, session_key: &str) -> Option<Paint> {
        let key = self.key;
        let (base, text) = viewport_text(&self.snapshot, key.start, key.end)?;
        let mut starts = line_starts(&text);
        if starts.len() < key.end - key.start {
            starts.push(text.len());
        }
        for offset in &mut starts {
            *offset += base;
        }
        let mut result = None;
        if self.snapshot.len_bytes() <= ape_parser::MAX_APG_INCREMENTAL_BYTES {
            if let Some((id, generation, bundle)) =
                ape_parser::load_or_get_apg_bundle(&self.store, &self.catalog, &self.lang)
            {
                let bytes = self.snapshot.slice_bytes(0, self.snapshot.len_bytes());
                result = ape_parser::with_buffer_parser(
                    session_key,
                    &Mutex::default(),
                    &self.store,
                    &self.catalog,
                    &id,
                    generation,
                    key.revision,
                    &bytes,
                    bundle,
                    |state| {
                        let tokens = state.highlight_viewport(key.start, key.end, &text)?;
                        let diagnostics = state.extract_syntax_diagnostics();
                        validate_diagnostics(&bytes, &diagnostics).ok()?;
                        let folds = state.extract_folds().map(|ranges| {
                            ranges
                                .into_iter()
                                .map(|range| FoldRegion {
                                    opener: range.start_line,
                                    end: range.end_line,
                                })
                                .collect()
                        });
                        Some((tokens, diagnostics, folds, state.last_stats.is_some()))
                    },
                )
                .flatten()
                .map(|(tokens, diagnostics, folds, edited)| {
                    (
                        "apg_cst",
                        id,
                        generation,
                        tokens,
                        diagnostics,
                        folds,
                        edited,
                    )
                });
            }
        }
        let (source, plugin_id, generation, mut tokens, diagnostics, folds, incremental) =
            if let Some(apg) = result {
                apg
            } else {
                // Older packs and buffers over the incremental CST limit may
                // still provide the bounded viewport projection.
                let (pkg, contribution, generation) = select_editor_view_package(
                    &self.catalog,
                    auto_ape::SYNTAX_V2_POINT,
                    &self.lang,
                )?;
                let bytes = self
                    .store
                    .read_contribution_payload(&pkg, &contribution)
                    .ok()?;
                let provider =
                    auto_ape::ViewportSyntaxProvider::prepare(contribution.payload, &bytes).ok()?;
                let req = auto_ape::ViewportSyntaxRequest {
                    document_revision: key.revision,
                    language: self.lang.clone(),
                    start_line: key.start,
                    text,
                    carry_state: None,
                };
                let resp = provider
                    .highlight_viewport_with_cancel(&req, &AtomicBool::new(false))
                    .ok()?;
                (
                    "syntax_v2",
                    pkg.id().to_owned(),
                    generation,
                    resp.tokens,
                    vec![],
                    None,
                    false,
                )
            };
        for token in &mut tokens {
            token.start += base;
            token.end += base;
        }
        Some(Paint {
            source,
            plugin_id,
            folds,
            incremental,
            highlight: Arc::new(Highlight {
                stamp: Stamp {
                    revision: key.revision,
                    generation,
                },
                language: self.lang.clone(),
                first_line: key.start,
                line_starts: starts,
                diagnostics,
                tokens,
            }),
        })
    }
}

fn worker() -> &'static SyncSender<Work> {
    static QUEUE: OnceLock<SyncSender<Work>> = OnceLock::new();
    QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Work>(16);
        std::thread::Builder::new()
            .name("auto-ape-paint".into())
            .spawn(move || {
                let mut owners: HashMap<String, Weak<()>> = HashMap::new();
                loop {
                    // Release sessions even if an inactive tab is dropped while
                    // there are no more redraws. Never move Rc trees across threads.
                    owners.retain(|key, owner| {
                        if owner.strong_count() == 0 {
                            ape_parser::forget_buffer_parser(key);
                            return false;
                        }
                        true
                    });
                    let work = if owners.is_empty() {
                        let Ok(job) = rx.recv() else {
                            break;
                        };
                        job
                    } else {
                        match rx.recv_timeout(Duration::from_millis(250)) {
                            Ok(job) => job,
                            Err(mpsc::RecvTimeoutError::Timeout) => continue,
                            Err(_) => break,
                        }
                    };
                    if work.owner.strong_count() == 0 {
                        continue;
                    }
                    let key = format!("paint:{}", work.key.instance);
                    if owners
                        .get(&key)
                        .is_some_and(|prev| !prev.ptr_eq(&work.owner))
                    {
                        ape_parser::forget_buffer_parser(&key);
                    }
                    owners.insert(key.clone(), work.owner.clone());
                    let _ = work.reply.send(work.prepare(&key));
                }
            })
            .expect("start editor parser worker");
        tx
    })
}

impl CodeEditorCore {
    pub(in crate::ui::code_editor::core) fn reset_ape_paint(&self) {
        *self.ape_paint.lock().unwrap() = PaintSlot::default();
        *self.ape_parser_meta.lock().unwrap() = None;
        self.ape_diagnostics.lock().unwrap().clear();
        self.clear_ape_fold_regions();
        self.clear_ape_decorations();
        ape_parser::forget_buffer_parser(self.key());
    }

    pub(super) fn retire_ape_paint(&self, catalog: &Catalog) {
        let mut slot = self.ape_paint.lock().unwrap();
        let obsolete = |key: FrameKey| key.catalog != catalog.revision();
        if slot.completed.is_some_and(obsolete)
            || slot.pending.as_ref().is_some_and(|p| obsolete(p.0))
        {
            *slot = PaintSlot::default();
            self.ape_diagnostics.lock().unwrap().clear();
            self.clear_ape_fold_regions();
        }
    }

    pub(super) fn ape_poll_interval(&self) -> Duration {
        if self.ape_paint.lock().unwrap().pending.is_some() {
            Duration::from_millis(16)
        } else {
            POLL_INTERVAL
        }
    }

    pub(super) fn parser_frame(
        &self,
        store: &PackageStore,
        catalog: &Catalog,
        lang: &str,
        start: usize,
        end: usize,
    ) -> Option<Overlay> {
        let key = FrameKey {
            instance: self.instance_gen(),
            revision: self.revision(),
            catalog: catalog.revision(),
            start,
            end,
        };
        let mut slot = self.ape_paint.lock().unwrap();
        if let Some((requested, rx)) = slot.pending.take() {
            match rx.try_recv() {
                Ok(paint) if key == requested && !self.is_disposed() => {
                    if let Some(result) = &paint {
                        let generation = result.highlight.stamp.generation;
                        if !catalog.is_active(generation) {
                            return None;
                        }
                        if let Some(regions) = &result.folds {
                            self.set_ape_fold_regions(generation, key.revision, regions.clone());
                        }
                        if result.source == "apg_cst" {
                            *self.ape_diagnostics.lock().unwrap() = EditorDiagnostics {
                                generation,
                                revision: key.revision,
                                items: result.highlight.diagnostics.clone(),
                            };
                        }
                    }
                    slot.visible = paint;
                    slot.completed = Some(key);
                    slot.painted_runs = 0;
                }
                Err(mpsc::TryRecvError::Empty) => slot.pending = Some((requested, rx)),
                _ => {}
            }
        }
        if slot.completed == Some(key) {
            return slot
                .visible
                .as_ref()
                .map(|p| Overlay(Some(p.highlight.clone())));
        }
        // No stale frame is painted while a reply for a new revision is pending.
        if slot
            .completed
            .is_some_and(|old| old.revision != key.revision || old.catalog != key.catalog)
        {
            slot.visible = None;
            slot.completed = None;
            self.ape_diagnostics.lock().unwrap().clear();
            self.clear_ape_fold_regions();
        }
        if slot.pending.is_none() {
            let snapshot = self.doc_snapshot();
            let apg = snapshot.len_bytes() <= ape_parser::MAX_APG_INCREMENTAL_BYTES
                && select_editor_view_package(catalog, auto_ape::EDITOR_PARSER_POINT, lang)
                    .is_some();
            if !apg
                && select_editor_view_package(catalog, auto_ape::SYNTAX_V2_POINT, lang).is_none()
            {
                return None;
            }
            let (reply, rx) = mpsc::channel();
            if worker()
                .try_send(Work {
                    key,
                    lang: lang.to_owned(),
                    snapshot,
                    store: store.clone(),
                    catalog: catalog.clone(),
                    owner: Arc::downgrade(&slot.owner),
                    reply,
                })
                .is_ok()
            {
                slot.pending = Some((key, rx));
            }
        }
        Some(Overlay(None))
    }

    pub(in crate::ui::code_editor::core) fn note_ape_draw(&self, overlay: &Overlay, runs: usize) {
        let mut slot = self.ape_paint.lock().unwrap();
        slot.painted_runs = match (&slot.visible, &overlay.0) {
            (Some(paint), Some(hl)) if Arc::ptr_eq(hl, &paint.highlight) => runs,
            _ => 0,
        };
    }

    pub(super) fn applied_paint(&self, detailed: bool) -> serde_json::Value {
        let lang = self.config().lang;
        let revision = self.revision();
        let slot = self.ape_paint.lock().unwrap();
        if let (Some(frame), Some(paint)) = (slot.completed, &slot.visible) {
            if frame.revision == revision
                && lang == paint.highlight.language
                && slot.pending.is_none()
            {
                return serde_json::json!({
                    "key": self.key(), "lang": lang, "source": paint.source,
                    "revision": revision, "plugin_id": paint.plugin_id,
                    "generation": paint.highlight.stamp.generation,
                    "start_line": frame.start, "end_line": frame.end,
                    "token_count": paint.highlight.tokens.len(),
                    "tokens": detailed.then_some(&paint.highlight.tokens),
                    "diagnostics": detailed.then_some(&paint.highlight.diagnostics),
                    "fold_count": paint.folds.as_ref().map_or(0, Vec::len),
                    "incremental": paint.incremental, "painted_runs": slot.painted_runs,
                });
            }
        }
        let pending = slot.pending.is_some();
        drop(slot);
        let old = self.ape.lock().unwrap();
        let visible = old
            .visible
            .as_ref()
            .filter(|v| v.stamp.revision == revision);
        serde_json::json!({
            "key": self.key(), "lang": lang, "revision": revision,
            "source": if pending { "pending" } else if visible.is_some() { "syntax_v1" } else { "plain" },
            "tokens": visible.filter(|_| detailed).map(|v| &v.tokens), "token_count": visible.map_or(0, |v| v.tokens.len()),
        })
    }
}

pub(super) fn paint_summary(key: &str) -> serde_json::Value {
    super::super::code_editor_with(key, |core| core.applied_paint(false))
        .unwrap_or_else(|| serde_json::json!({"key": key, "source": "none"}))
}

/// The displayed paint, never a request to recompute syntax.
pub fn ape_paint_state(key: &str) -> serde_json::Value {
    super::super::code_editor_with(key, |core| core.applied_paint(true))
        .unwrap_or_else(|| serde_json::json!({"key": key, "source": "none"}))
}

impl Overlay {
    pub(in crate::ui::code_editor::core) fn diagnostic_spans(
        &self,
        line: usize,
        len: usize,
    ) -> impl Iterator<Item = (usize, usize)> + '_ {
        let hl = self.0.as_deref();
        let first = hl
            .and_then(|h| h.line_starts.get(line.checked_sub(h.first_line)?))
            .copied();
        hl.into_iter()
            .flat_map(|h| &h.diagnostics)
            .filter_map(move |d| {
                let offset = first?;
                if d.start > offset + len || d.end < offset || (d.end == offset && d.start < offset)
                {
                    return None;
                }
                Some((d.start.saturating_sub(offset), (d.end - offset).min(len)))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::code_editor::core::{render, rope::Rope, CodeEditorConfig};

    #[test]
    fn plan039_viewport_preserves_absolute_offsets_and_limits() {
        let text = "一\r\nfoo\r\nbar\r\n四";
        let snapshot = Rope::from_str(text).snapshot();
        assert_eq!(
            viewport_text(&snapshot, 1, 3),
            Some((5, "foo\r\nbar".into()))
        );
        assert_eq!(viewport_text(&snapshot, 3, 99), Some((15, "四".into())));
        assert_eq!(viewport_text(&snapshot, 1, 1), None);
        let long =
            "a".repeat(ape_parser::MAX_APG_INCREMENTAL_BYTES.max(auto_ape::MAX_VIEWPORT_BYTES) + 1);
        let snapshot = Rope::from_str(&format!("{long}\nx")).snapshot();
        assert_eq!(viewport_text(&snapshot, 0, 1), None);
        assert_eq!(
            viewport_text(&snapshot, 1, 2),
            Some((long.len() + 1, "x".into()))
        );
    }

    #[test]
    fn plan039_apg_draw_list_incremental_diagnostics_and_revocation() {
        let package = std::env::var_os("AUTO_EDIT_TEST_TS_PKG")
            .map(std::path::PathBuf::from)
            .expect(
                "prepare typescript.apepkg via auto-parser pack-all and set AUTO_EDIT_TEST_TS_PKG",
            );
        let tmp = tempfile::tempdir().unwrap();
        let store = PackageStore::for_host(tmp.path(), "autoedit").unwrap();
        let catalog = store
            .apply(0, Command::Install(&package))
            .expect("install prepared TypeScript fixture");
        let mut fs = FontSystem::new();
        let ed = CodeEditorCore::new(
            "plan039-ts-draw",
            CodeEditorConfig {
                lang: "ape:.ts".into(),
                ..Default::default()
            },
            &mut fs,
        );
        let theme = CodeEditorTheme::dark("blue");
        let draw = |fs: &mut FontSystem| {
            let started = Instant::now();
            loop {
                let list = render::render_using(
                    &ed,
                    fs,
                    640.0,
                    380.0,
                    Some(&theme),
                    |lang, first, end| ed.parser_frame(&store, &catalog, lang, first, end),
                );
                let state = ed.applied_paint(true);
                if state["source"] == "apg_cst" {
                    assert_eq!(state["revision"], list.revision);
                    return (list, state);
                }
                assert!(
                    started.elapsed() < Duration::from_secs(2),
                    "waiting for APG frame: {state}"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let code = "class Greeter {\n    greet(name: string): string {\n        return name;\n    }\n}\n\nfunction main(): number {\n    return 42;\n}\n";
        ed.set_text(code, &mut fs);
        let (list, state) = draw(&mut fs);
        assert_eq!(state["painted_runs"], list.text_runs.len());
        assert!(list.text_runs.iter().any(|run| run.text.trim() == "class"
            && render::rgba_to_cosmic(run.color) == render::rgba_to_cosmic(theme.syntax.keyword)));
        assert!(!list.gutter.unwrap().folds.is_empty());
        assert!(state["fold_count"].as_u64().unwrap() > 0);
        ed.set_text(&code.replace("42", "99"), &mut fs);
        assert_eq!(ed.applied_paint(true)["source"], "plain");
        let (list, state) = draw(&mut fs);
        assert_eq!(state["incremental"], true);
        assert!(list.text_runs.iter().any(|r| r.text.trim() == "99"));
        ed.set_text("function broken( {\n    return ;\n", &mut fs);
        let (list, state) = draw(&mut fs);
        assert!(!state["diagnostics"].as_array().unwrap().is_empty());
        assert!(!list.syntax_errors.is_empty());
        let revoked = store
            .apply(
                catalog.revision(),
                Command::Revoke(state["plugin_id"].as_str().unwrap()),
            )
            .unwrap();
        ed.retire_ape_paint(&revoked);
        assert_eq!(ed.applied_paint(true)["source"], "plain");
        assert!(ed.ape_diagnostics.lock().unwrap().items.is_empty());
        assert!(ed.ape_fold_regions.lock().unwrap().is_none());
        assert!(ed.parser_frame(&store, &revoked, "ape:.ts", 0, 2).is_none());
    }
}
