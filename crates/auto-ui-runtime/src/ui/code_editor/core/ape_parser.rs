//! PLAN-1433 / PLAN-1434 (Wave VII-A / VII-B): Per-buffer incremental APG (`editor.parser/v1`)
//! runtime bridge and bounded in-process Tier A `WorkspaceSymbolIndex`.
//!
//! Pure Layer-A module: depends only on `auto-ape` and `auto-parser-core`
//! (zero `ace-core` HIR / `ace-lowering` / `auto-parser-dialect` dependencies).
//!
//! Note: `ParserSession` / `InjectionSession` contain `Rc` internally
//! (`PageStore`/`Page`/`CstBlock`), so live per-buffer sessions live in a
//! `thread_local!` map keyed by editor key while `CodeEditorCore` holds only
//! `Send + Sync` metadata (`ParserMeta`). `WorkspaceSymbolIndex` is `Send + Sync`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};

use auto_ape::{
    Catalog, Category, Contribution, DiagnosticItem, DiagnosticSeverity, DocumentEventKind,
    FoldingKind, FoldingRange, LspDocumentSymbol, LspLocation, LspPosition, LspRange, OutlineItem,
    Package, PackageStore, Token, EDITOR_PARSER_POINT, MAX_DIAGNOSTICS, MAX_OUTLINE_ITEMS,
    MAX_OUTLINE_TITLE_BYTES, MAX_TOKENS,
};
use auto_parser_core::{
    extract_file_symbols, fold_session, highlight_injected_session, highlight_session,
    outline_tree_session, safe_kind_name, ApgArtifact, FoldKind, FoldProgram, HighlightKind,
    HighlightProgram, HoverSummary, IncrementalStats, InjectionProgram, InjectionSession,
    LanguageRegistry, LineRange, NavLocation, OutlineKind, OutlineNode, OutlineProgram,
    ParserSession, SymbolEntry, SymbolProgram, TextEditSpec, WorkspaceSymbolIndex, FLAG_ERROR,
    FLAG_MISSING,
};

/// Documents larger than this skip full in-memory incremental CST and fall back to viewport `editor.syntax/v2`.
pub(crate) const MAX_APG_INCREMENTAL_BYTES: usize = 512 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ArtifactCacheKey {
    plugin_id: String,
    generation: u64,
    grammar_sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct WorkspaceIndexKey {
    workspace_root: String,
    plugin_id: String,
    generation: u64,
}

struct WorkspaceIndexState {
    index: WorkspaceSymbolIndex,
    scanned_once: bool,
    open_uris: HashSet<String>,
}

impl Default for WorkspaceIndexState {
    fn default() -> Self {
        Self {
            index: WorkspaceSymbolIndex::default(),
            scanned_once: false,
            open_uris: HashSet::new(),
        }
    }
}

/// Decoded APG artifact + lazily decoded query programs, shared across buffers of the same generation.
pub(crate) struct CachedApgBundle {
    pub(crate) artifact: Arc<ApgArtifact>,
    pub(crate) highlights: Option<HighlightProgram>,
    pub(crate) folds: Option<FoldProgram>,
    pub(crate) outline: Option<OutlineProgram>,
    pub(crate) injections: Option<InjectionProgram>,
    pub(crate) symbols: Option<SymbolProgram>,
    pub(crate) suffixes: Vec<String>,
}

/// `Send + Sync` metadata mirrored on `CodeEditorCore` for cross-thread catalog eviction & inspection.
#[derive(Clone, Debug)]
pub(crate) struct ParserMeta {
    pub(crate) generation: u64,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) last_stats: Option<IncrementalStats>,
}

impl ParserMeta {
    pub(crate) fn is_retired(&self, catalog: &Catalog) -> bool {
        !catalog.is_active(self.generation)
    }
}

enum ActiveSession {
    Plain(ParserSession),
    Injected(InjectionSession),
}

impl ActiveSession {
    fn parser(&self) -> &ParserSession {
        match self {
            Self::Plain(s) => s,
            Self::Injected(inj) => inj.parent(),
        }
    }

    fn apply_edits(&mut self, edits: &[TextEditSpec]) -> auto_parser_core::Result<IncrementalStats> {
        match self {
            Self::Plain(s) => s.apply_edits(edits),
            Self::Injected(inj) => inj.apply_edits(edits).map(|stats| stats.parent),
        }
    }
}

#[derive(Default)]
struct ApgArtifactCache {
    entries: HashMap<ArtifactCacheKey, Arc<CachedApgBundle>>,
}

fn global_apg_cache() -> &'static Mutex<ApgArtifactCache> {
    static CACHE: OnceLock<Mutex<ApgArtifactCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(ApgArtifactCache::default()))
}

fn global_workspace_indexes() -> &'static Mutex<HashMap<WorkspaceIndexKey, WorkspaceIndexState>> {
    static INDEXES: OnceLock<Mutex<HashMap<WorkspaceIndexKey, WorkspaceIndexState>>> =
        OnceLock::new();
    INDEXES.get_or_init(|| Mutex::new(HashMap::new()))
}

thread_local! {
    static BUFFER_PARSERS: RefCell<HashMap<String, BufferParserState>> = RefCell::new(HashMap::new());
}

pub(super) fn forget_buffer_parser(key: &str) {
    BUFFER_PARSERS.with(|map| { map.borrow_mut().remove(key); });
}

fn normalize_ws_key(root: &Path) -> String {
    root.canonicalize()
        .unwrap_or_else(|_| root.to_path_buf())
        .to_string_lossy()
        .replace('\\', "/")
}

pub(crate) fn evict_retired_artifacts(catalog: &Catalog) {
    let mut cache = global_apg_cache().lock().unwrap();
    cache
        .entries
        .retain(|key, _| catalog.is_active(key.generation));
    drop(cache);
    let mut indexes = global_workspace_indexes().lock().unwrap();
    indexes.retain(|key, _| catalog.is_active(key.generation));
    drop(indexes);
    BUFFER_PARSERS.with(|map| {
        map.borrow_mut()
            .retain(|_, st| !st.discard_if_retired(catalog));
    });
}

#[cfg(test)]
pub(crate) fn live_artifact_count() -> usize {
    global_apg_cache().lock().unwrap().entries.len()
}

#[cfg(test)]
pub(crate) fn live_workspace_index_count() -> usize {
    global_workspace_indexes().lock().unwrap().len()
}

#[cfg(test)]
pub(crate) fn workspace_index_cross_file_rebuilds(
    workspace_root: &Path,
    plugin_id: &str,
) -> Option<u64> {
    let ws = normalize_ws_key(workspace_root);
    let map = global_workspace_indexes().lock().unwrap();
    map.iter()
        .find(|(k, _)| k.workspace_root == ws && k.plugin_id == plugin_id)
        .map(|(_, st)| st.index.stats().cross_file_rebuilds)
}

#[cfg(test)]
pub(crate) fn has_buffer_parser(key: &str) -> bool {
    BUFFER_PARSERS.with(|map| map.borrow().contains_key(key))
}

#[cfg(test)]
pub(crate) fn verify_buffer_parser_eq_fresh(key: &str) -> bool {
    BUFFER_PARSERS.with(|map| {
        map.borrow()
            .get(key)
            .is_some_and(|st| st.session.parser().verify_eq_fresh().is_ok())
    })
}

/// Decode before installation, outside the cache. Invalid queries and ABI
/// mismatches must never replace a known working generation.
pub(super) fn validate_distribution(path: &Path) -> Result<(), auto_ape::Error> {
    for (contrib, bundle) in auto_ape::store::inspect_parser_bundles(path)? {
        if decode_bundle(bundle, &contrib).is_none() {
            return Err(auto_ape::Error::Compatibility("invalid APG or query ABI".into()));
        }
    }
    Ok(())
}

pub(super) fn decode_bundle(bundle_bytes: auto_ape::EditorParserBundleBytes, contrib: &Contribution) -> Option<Arc<CachedApgBundle>> {
    let artifact = ApgArtifact::decode(&bundle_bytes.grammar_apg).ok()?;
    let parse_abi = |raw: &str| -> Option<u16> {
        raw.rsplit('/').next().and_then(|s| s.parse::<u16>().ok())
    };
    if artifact.program.grammar_id().as_str() != bundle_bytes.manifest.grammar_id
        || artifact.header.container_version != bundle_bytes.manifest.container_version
        || parse_abi(&artifact.header.abi.scanner_abi_version)
            != Some(bundle_bytes.manifest.scanner_abi)
        || parse_abi(&artifact.header.abi.parser_abi_version)
            != Some(bundle_bytes.manifest.parser_abi)
    {
        return None;
    }
    let highlights = artifact.decode_highlights().ok()?;
    let folds = artifact.decode_folds().ok()?;
    let outline = artifact.decode_outline().ok()?;
    let injections = artifact.decode_injections().ok()?;
    let symbols = match bundle_bytes.symbols.as_deref() {
        Some(sym_bytes) => Some(SymbolProgram::decode_canonical(sym_bytes, &artifact.program).ok()?),
        None => artifact.decode_symbols().ok()?,
    };
    let suffixes = contrib.suffixes.clone();
    Some(Arc::new(CachedApgBundle {
        artifact: Arc::new(artifact),
        highlights,
        folds,
        outline,
        injections,
        symbols,
        suffixes,
    }))
}

fn load_or_get_apg_bundle_for_entry(
    store: &PackageStore,
    pkg: &Package,
    contrib: &Contribution,
    generation: u64,
) -> Option<Arc<CachedApgBundle>> {
    let manifest_bytes = store.read_contribution_payload(pkg, contrib).ok()?;
    let manifest = auto_ape::parse_editor_parser_manifest(&manifest_bytes).ok()?;
    let cache_key = ArtifactCacheKey {
        plugin_id: pkg.id().to_string(),
        generation,
        grammar_sha256: manifest.grammar_sha256.clone(),
    };
    if let Some(hit) = global_apg_cache().lock().unwrap().entries.get(&cache_key) {
        return Some(Arc::clone(hit));
    }
    let bundle_bytes = store.read_editor_parser_bundle(pkg, contrib).ok()?;
    let cached = decode_bundle(bundle_bytes, contrib)?;
    let mut cache = global_apg_cache().lock().unwrap();
    let entry = cache
        .entries
        .entry(cache_key)
        .or_insert_with(|| Arc::clone(&cached));
    Some(Arc::clone(entry))
}

pub(crate) fn load_or_get_apg_bundle(
    store: &PackageStore,
    catalog: &Catalog,
    lang: &str,
) -> Option<(String, u64, Arc<CachedApgBundle>)> {
    let (pkg, contrib, generation) =
        super::ape::select_editor_view_package(catalog, EDITOR_PARSER_POINT, lang)?;
    let bundle = load_or_get_apg_bundle_for_entry(store, &pkg, &contrib, generation)?;
    Some((pkg.id().to_string(), generation, bundle))
}

fn build_language_registry(
    store: &PackageStore,
    catalog: &Catalog,
    exclude_plugin_id: &str,
) -> LanguageRegistry {
    let mut registry = LanguageRegistry::new();
    let Ok(entries) = catalog.select_all_for_point(EDITOR_PARSER_POINT) else {
        return registry;
    };
    for (pkg, contrib, generation) in entries {
        if pkg.id() == exclude_plugin_id {
            continue;
        }
        let Some(child_bundle) =
            load_or_get_apg_bundle_for_entry(store, pkg, &contrib, generation)
        else {
            continue;
        };
        let prog_name = child_bundle.artifact.program.name.clone();
        let _ = registry.register_program(
            None,
            child_bundle.artifact.program.clone(),
            child_bundle.highlights.clone(),
            child_bundle.folds.clone(),
        );
        if let Some(contrib_lang) = contrib.language.as_deref() {
            if !contrib_lang.eq_ignore_ascii_case(&prog_name) {
                let _ = registry.register_program(
                    Some(contrib_lang),
                    child_bundle.artifact.program.clone(),
                    child_bundle.highlights.clone(),
                    child_bundle.folds.clone(),
                );
            }
        }
    }
    for (language, child) in super::ape::autoedit::injection_defaults(catalog) {
        let _ = registry.register_program(
            Some(&language),
            child.artifact.program.clone(),
            child.highlights.clone(),
            child.folds.clone(),
        );
    }
    registry
}

fn create_active_session(
    store: &PackageStore,
    catalog: &Catalog,
    plugin_id: &str,
    bundle: &CachedApgBundle,
    current_text: &str,
) -> Option<ActiveSession> {
    if let Some(inj_prog) = bundle.injections.as_ref() {
        let registry = build_language_registry(store, catalog, plugin_id);
        let inj_session = InjectionSession::new(
            bundle.artifact.program.clone(),
            bundle.highlights.clone(),
            inj_prog.clone(),
            registry,
            current_text,
        )
        .ok()?;
        Some(ActiveSession::Injected(inj_session))
    } else {
        let session = ParserSession::new(bundle.artifact.program.clone(), current_text).ok()?;
        Some(ActiveSession::Plain(session))
    }
}

/// Sync the thread-local `BufferParserState` for `key`, mirror `ParserMeta` onto `meta_slot`,
/// and run `f` against the active state.
#[allow(clippy::too_many_arguments)]
pub(crate) fn with_buffer_parser<R>(
    key: &str,
    meta_slot: &Mutex<Option<ParserMeta>>,
    store: &PackageStore,
    catalog: &Catalog,
    plugin_id: &str,
    generation: u64,
    revision: u64,
    current_text: &str,
    bundle: Arc<CachedApgBundle>,
    f: impl FnOnce(&BufferParserState) -> R,
) -> Option<R> {
    let catalog_revision = catalog.revision();
    let has_injections = bundle.injections.is_some();
    BUFFER_PARSERS.with(|map| {
        let mut map = map.borrow_mut();
        map.retain(|_, st| !st.discard_if_retired(catalog));
        let entry = map.get_mut(key);
        let updated = match entry {
            Some(existing)
                if existing.plugin_id == plugin_id
                    && existing.generation == generation
                    && (!has_injections || existing.catalog_revision == catalog_revision) =>
            {
                if existing.revision == revision && existing.last_text == current_text {
                    false
                } else if existing.last_text == current_text {
                    existing.revision = revision;
                    true
                } else {
                    let edit = minimal_utf8_edit(&existing.last_text, current_text);
                    match existing.session.apply_edits(&[edit]) {
                        Ok(stats) => {
                            existing.last_text.clear();
                            existing.last_text.push_str(current_text);
                            existing.revision = revision;
                            existing.last_stats = Some(stats);
                            true
                        }
                        Err(_) => {
                            let session = create_active_session(
                                store,
                                catalog,
                                plugin_id,
                                &bundle,
                                current_text,
                            )?;
                            *existing = BufferParserState {
                                plugin_id: plugin_id.to_string(),
                                generation,
                                catalog_revision,
                                revision,
                                last_text: current_text.to_string(),
                                session,
                                bundle,
                                last_stats: None,
                            };
                            true
                        }
                    }
                }
            }
            _ => {
                let session =
                    create_active_session(store, catalog, plugin_id, &bundle, current_text)?;
                map.insert(
                    key.to_string(),
                    BufferParserState {
                        plugin_id: plugin_id.to_string(),
                        generation,
                        catalog_revision,
                        revision,
                        last_text: current_text.to_string(),
                        session,
                        bundle,
                        last_stats: None,
                    },
                );
                true
            }
        };
        let state = map.get(key)?;
        if updated {
            *meta_slot.lock().unwrap() = Some(ParserMeta {
                generation: state.generation,
                last_stats: state.last_stats.clone(),
            });
        }
        Some(f(state))
    })
}

/// Sync the live buffer parser, extract its Tier A `FileSymbolTable`, update `WorkspaceSymbolIndex`,
/// and return nested LSP `DocumentSymbol`s plus flat `OutlineItem`s.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tier_a_sync_and_symbols(
    key: &str,
    meta_slot: &Mutex<Option<ParserMeta>>,
    store: &PackageStore,
    catalog: &Catalog,
    plugin_id: &str,
    generation: u64,
    revision: u64,
    uri: &str,
    workspace_root: &Path,
    current_text: &str,
    bundle: Arc<CachedApgBundle>,
) -> Option<(Vec<LspDocumentSymbol>, Vec<OutlineItem>)> {
    let text_len = current_text.len();
    let table = with_buffer_parser(
        key,
        meta_slot,
        store,
        catalog,
        plugin_id,
        generation,
        revision,
        current_text,
        bundle,
        |state| {
            let sym_prog = state.bundle.symbols.as_ref()?;
            extract_file_symbols(uri, state.session.parser(), sym_prog).ok()
        },
    )??;

    let symbols: Vec<LspDocumentSymbol> = table.symbols.iter().map(symbol_entry_to_lsp).collect();
    let outline = flatten_symbol_entries_to_outline(&table.symbols, current_text);

    let ws_key = WorkspaceIndexKey {
        workspace_root: normalize_ws_key(workspace_root),
        plugin_id: plugin_id.to_string(),
        generation,
    };
    let mut map = global_workspace_indexes().lock().unwrap();
    map.retain(|k, _| catalog.is_active(k.generation));
    let ws = map.entry(ws_key).or_default();
    ws.open_uris.insert(uri.to_string());
    let _ = ws.index.upsert_file_table(table, text_len);
    Some((symbols, outline))
}

/// Sync the active buffer, lazily scan `workspace_root` once, and serve Tier A `definition`,
/// `references`, or `hover`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tier_a_navigate(
    key: &str,
    meta_slot: &Mutex<Option<ParserMeta>>,
    store: &PackageStore,
    catalog: &Catalog,
    plugin_id: &str,
    generation: u64,
    revision: u64,
    uri: &str,
    workspace_root: &Path,
    current_text: &str,
    bundle: Arc<CachedApgBundle>,
    mode: &str,
    line_0: usize,
    col_0: usize,
) -> Option<(Vec<LspLocation>, Option<HoverSummary>)> {
    let text_len = current_text.len();
    let bundle_for_scan = Arc::clone(&bundle);
    let table = with_buffer_parser(
        key,
        meta_slot,
        store,
        catalog,
        plugin_id,
        generation,
        revision,
        current_text,
        bundle,
        |state| {
            let sym_prog = state.bundle.symbols.as_ref()?;
            extract_file_symbols(uri, state.session.parser(), sym_prog).ok()
        },
    )??;

    let sym_prog = bundle_for_scan.symbols.as_ref()?;
    let ws_key = WorkspaceIndexKey {
        workspace_root: normalize_ws_key(workspace_root),
        plugin_id: plugin_id.to_string(),
        generation,
    };
    let mut map = global_workspace_indexes().lock().unwrap();
    map.retain(|k, _| catalog.is_active(k.generation));
    let ws = map.entry(ws_key).or_default();
    ws.open_uris.insert(uri.to_string());
    let _ = ws.index.upsert_file_table(table, text_len);
    if !ws.scanned_once {
        ws.scanned_once = true;
        let _ = ws.index.scan_workspace_dir(
            workspace_root,
            &bundle_for_scan.suffixes,
            &bundle_for_scan.artifact.program,
            sym_prog,
            &ws.open_uris,
            &AtomicBool::new(false),
        );
    }

    let line_1 = line_0 as u64 + 1;
    let col_1 = col_0 as u64 + 1;
    let hover = ws.index.hover_at(uri, line_1, col_1);
    let locations: Vec<NavLocation> = match mode {
        "definition" => ws.index.find_definitions(uri, line_1, col_1),
        "references" => ws.index.find_references(uri, line_1, col_1, true),
        "hover" => hover
            .as_ref()
            .map(|h| {
                vec![NavLocation {
                    uri: h.uri.clone(),
                    line: h.line,
                    col: h.col,
                    end_line: h.line,
                    end_col: h.col.saturating_add(h.name.len() as u64),
                }]
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let lsp_locs = locations.into_iter().map(nav_to_lsp_location).collect();
    Some((lsp_locs, hover))
}

/// Closing a tab or changing language/workspace invalidates the live overlay,
/// even if the previous parser bundle has since been unloaded.
pub(crate) fn forget_workspace_document(root: &Path, uri: &str) {
    let root = normalize_ws_key(root);
    let mut map = global_workspace_indexes().lock().unwrap();
    map.retain(|key, ws| {
        if key.workspace_root == root && ws.open_uris.remove(uri) {
            ws.index.remove_file(uri);
            ws.scanned_once = false;
            return !ws.open_uris.is_empty();
        }
        true
    });
}

/// Update `WorkspaceSymbolIndex` in response to document lifecycle events (`DidOpen`/`DidChange`/`DidSave`/`DidClose`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tier_a_on_doc_event(
    store: &PackageStore,
    catalog: &Catalog,
    key: &str,
    meta_slot: &Mutex<Option<ParserMeta>>,
    kind: DocumentEventKind,
    uri: &str,
    workspace_root: &Path,
    lang: &str,
    revision: u64,
    text: &str,
) -> bool {
    if text.len() > MAX_APG_INCREMENTAL_BYTES {
        return false;
    }
    let Some((plugin_id, generation, bundle)) = load_or_get_apg_bundle(store, catalog, lang) else {
        return false;
    };
    if bundle.symbols.is_none() {
        return false;
    }
    let ws_key = WorkspaceIndexKey {
        workspace_root: normalize_ws_key(workspace_root),
        plugin_id: plugin_id.clone(),
        generation,
    };
    match kind {
        DocumentEventKind::DidOpen | DocumentEventKind::DidChange | DocumentEventKind::DidSave => {
            tier_a_sync_and_symbols(
                key,
                meta_slot,
                store,
                catalog,
                &plugin_id,
                generation,
                revision,
                uri,
                workspace_root,
                text,
                bundle,
            )
            .is_some()
        }
        DocumentEventKind::DidClose => {
            let mut map = global_workspace_indexes().lock().unwrap();
            if let Some(ws) = map.get_mut(&ws_key) {
                ws.open_uris.remove(uri);
                // Never leave an unsaved in-memory declaration in the index.
                // The next lookup re-reads its disk copy if there is one.
                ws.index.remove_file(uri);
                ws.scanned_once = false;
                true
            } else {
                false
            }
        }
    }
}

/// Per-buffer incremental CST state bound to a specific `(plugin_id, generation, revision)`.
pub(crate) struct BufferParserState {
    pub(crate) plugin_id: String,
    pub(crate) generation: u64,
    pub(crate) catalog_revision: u64,
    pub(crate) revision: u64,
    pub(crate) last_text: String,
    session: ActiveSession,
    pub(crate) bundle: Arc<CachedApgBundle>,
    pub(crate) last_stats: Option<IncrementalStats>,
}

impl BufferParserState {
    pub(crate) fn discard_if_retired(&mut self, catalog: &Catalog) -> bool {
        !catalog.is_active(self.generation)
    }

    /// Compute viewport-relative, strictly ascending non-overlapping `Token`s for `[start_line_0, end_line_0)`.
    pub(crate) fn highlight_viewport(
        &self,
        start_line_0: usize,
        end_line_0: usize,
        viewport_text: &str,
    ) -> Option<Vec<Token>> {
        let line_count = self.last_text.lines().count().max(1);
        let vp_start_line_1 = (start_line_0.min(line_count.saturating_sub(1)) + 1) as u64;
        let vp_end_line_1 = if end_line_0 == 0 {
            line_count as u64
        } else {
            end_line_0.max(start_line_0 + 1).min(line_count) as u64
        };
        let range = LineRange {
            start_line: vp_start_line_1,
            end_line: vp_end_line_1,
        };
        let vp_byte_start = line_byte_offset(&self.last_text, start_line_0)?;
        let vp_byte_end = vp_byte_start.saturating_add(viewport_text.len());
        let raw_spans: Vec<(u64, u64, HighlightKind)> = match &self.session {
            ActiveSession::Injected(inj) => highlight_injected_session(inj, Some(range))
                .ok()?
                .into_iter()
                .map(|sp| (sp.start, sp.end, sp.capture))
                .collect(),
            ActiveSession::Plain(s) => {
                let hl = self.bundle.highlights.as_ref()?;
                highlight_session(s, hl, Some(range))
                    .ok()?
                    .into_iter()
                    .map(|sp| (sp.start, sp.end, sp.capture))
                    .collect()
            }
        };
        Some(project_viewport_tokens(
            raw_spans,
            vp_byte_start,
            vp_byte_end,
            viewport_text,
        ))
    }

    pub(crate) fn extract_folds(&self) -> Option<Vec<FoldingRange>> {
        let folds = self.bundle.folds.as_ref()?;
        let regions = fold_session(self.session.parser(), folds).ok()?;
        let mut out = Vec::with_capacity(regions.len());
        for r in regions {
            if r.end_line <= r.start_line || r.start_line == 0 {
                continue;
            }
            let kind = match r.kind {
                FoldKind::Region => FoldingKind::Region,
                FoldKind::Comment => FoldingKind::Comment,
                FoldKind::Imports => FoldingKind::Imports,
            };
            out.push(FoldingRange {
                start_line: (r.start_line - 1) as usize,
                end_line: (r.end_line - 1) as usize,
                kind,
                collapsed_text: None,
            });
        }
        out.sort_by_key(|r| (r.start_line, r.end_line));
        out.dedup_by(|a, b| a.start_line == b.start_line && a.end_line == b.end_line);
        Some(out)
    }

    pub(crate) fn extract_outline(&self) -> Option<(Vec<LspDocumentSymbol>, Vec<OutlineItem>)> {
        let prog = self.bundle.outline.as_ref()?;
        let nodes = outline_tree_session(self.session.parser(), Some(prog)).ok()?;
        let symbols: Vec<LspDocumentSymbol> = nodes.iter().map(outline_node_to_lsp_symbol).collect();
        let mut flat = Vec::new();
        flatten_outline_nodes(&nodes, &mut flat);
        let mut items = Vec::new();
        let mut prev_start: Option<usize> = None;
        for node in flat {
            if items.len() >= MAX_OUTLINE_ITEMS {
                break;
            }
            let start = (node.start as usize).min(self.last_text.len());
            let end = (node.end as usize).min(self.last_text.len());
            if start >= end
                || !self.last_text.is_char_boundary(start)
                || !self.last_text.is_char_boundary(end)
                || prev_start.is_some_and(|p| start <= p)
            {
                continue;
            }
            let mut title = node.name.trim().to_string();
            if title.is_empty() {
                continue;
            }
            if title.len() > MAX_OUTLINE_TITLE_BYTES {
                let mut cut = MAX_OUTLINE_TITLE_BYTES;
                while cut > 0 && !title.is_char_boundary(cut) {
                    cut -= 1;
                }
                title.truncate(cut);
            }
            items.push(OutlineItem {
                title,
                level: node.level.clamp(1, 6),
                start,
                end,
            });
            prev_start = Some(start);
        }
        Some((symbols, items))
    }

    /// Collect bounded `ERROR` / `MISSING` CST syntax diagnostics clamped to valid UTF-8 boundaries.
    pub(crate) fn extract_syntax_diagnostics(&self) -> Vec<DiagnosticItem> {
        let parser = self.session.parser();
        let tree = &parser.output().tree;
        if !tree.has_errors() && parser.output().lex_diags.is_empty() {
            return Vec::new();
        }
        let text = &self.last_text;
        let len = text.len();
        let mut diags = Vec::new();
        let mut stack = vec![tree.root];
        let mut kids = Vec::new();
        while let Some(id) = stack.pop() {
            if diags.len() >= MAX_DIAGNOSTICS {
                break;
            }
            let nd = tree.node(id);
            let is_missing = nd.flags & FLAG_MISSING != 0;
            let is_error = nd.flags & FLAG_ERROR != 0;
            if is_missing || is_error {
                let (raw_s, raw_e) = tree.abs_range(id);
                let mut start = (raw_s as usize).min(len);
                let mut end = (raw_e as usize).min(len).max(start);
                while start > 0 && !text.is_char_boundary(start) {
                    start -= 1;
                }
                while end < len && !text.is_char_boundary(end) {
                    end += 1;
                }
                if end < start {
                    end = start;
                }
                let kind_name = safe_kind_name(parser.program(), nd.kind);
                let (code, message) = if is_missing {
                    (
                        "syntax.missing",
                        format!("missing syntax element `{kind_name}`"),
                    )
                } else {
                    (
                        "syntax.error",
                        format!("unexpected syntax near `{kind_name}`"),
                    )
                };
                diags.push(DiagnosticItem {
                    start,
                    end,
                    severity: DiagnosticSeverity::Error,
                    code: Some(code.to_string()),
                    message,
                });
                continue;
            }
            kids.clear();
            tree.for_each_child(id, |c, _| kids.push(c));
            for c in kids.drain(..).rev() {
                stack.push(c);
            }
        }
        diags
    }
}

fn nav_to_lsp_location(loc: NavLocation) -> LspLocation {
    LspLocation {
        uri: loc.uri,
        range: LspRange {
            start: LspPosition {
                line: loc.line.saturating_sub(1) as u32,
                character: loc.col.saturating_sub(1) as u32,
            },
            end: LspPosition {
                line: loc.end_line.saturating_sub(1) as u32,
                character: loc.end_col.saturating_sub(1) as u32,
            },
        },
    }
}

fn symbol_entry_to_lsp(sym: &SymbolEntry) -> LspDocumentSymbol {
    let range = LspRange {
        start: LspPosition {
            line: sym.line.saturating_sub(1) as u32,
            character: sym.col.saturating_sub(1) as u32,
        },
        end: LspPosition {
            line: sym.end_line.saturating_sub(1) as u32,
            character: sym.end_col.saturating_sub(1) as u32,
        },
    };
    let selection_range = LspRange {
        start: LspPosition {
            line: sym.name_line.saturating_sub(1) as u32,
            character: sym.name_col.saturating_sub(1) as u32,
        },
        end: LspPosition {
            line: sym.name_end_line.saturating_sub(1) as u32,
            character: sym.name_end_col.saturating_sub(1) as u32,
        },
    };
    LspDocumentSymbol {
        name: sym.name.clone(),
        detail: sym.params.clone(),
        kind: sym.kind.to_lsp_kind(),
        range,
        selection_range,
        children: sym.children.iter().map(symbol_entry_to_lsp).collect(),
    }
}

fn flatten_symbol_entries_to_outline(symbols: &[SymbolEntry], text: &str) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    let mut prev_start: Option<usize> = None;
    fn walk(
        entries: &[SymbolEntry],
        depth: u8,
        text: &str,
        items: &mut Vec<OutlineItem>,
        prev_start: &mut Option<usize>,
    ) {
        for sym in entries {
            if items.len() >= MAX_OUTLINE_ITEMS {
                break;
            }
            let start = (sym.start as usize).min(text.len());
            let end = (sym.end as usize).min(text.len());
            if start < end
                && text.is_char_boundary(start)
                && text.is_char_boundary(end)
                && prev_start.is_none_or(|p| start > p)
            {
                let mut title = sym.name.trim().to_string();
                if !title.is_empty() {
                    if title.len() > MAX_OUTLINE_TITLE_BYTES {
                        let mut cut = MAX_OUTLINE_TITLE_BYTES;
                        while cut > 0 && !title.is_char_boundary(cut) {
                            cut -= 1;
                        }
                        title.truncate(cut);
                    }
                    items.push(OutlineItem {
                        title,
                        level: depth.clamp(1, 6),
                        start,
                        end,
                    });
                    *prev_start = Some(start);
                }
            }
            walk(&sym.children, depth.saturating_add(1), text, items, prev_start);
        }
    }
    walk(symbols, 1, text, &mut items, &mut prev_start);
    items
}

fn project_viewport_tokens(
    spans: Vec<(u64, u64, HighlightKind)>,
    vp_byte_start: usize,
    vp_byte_end: usize,
    viewport_text: &str,
) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut prev_end = 0usize;
    for (raw_s, raw_e, capture) in spans {
        if tokens.len() >= MAX_TOKENS {
            break;
        }
        let Some(category) = map_highlight_kind(capture) else {
            continue;
        };
        let abs_s = raw_s as usize;
        let abs_e = raw_e as usize;
        if abs_e <= vp_byte_start || abs_s >= vp_byte_end {
            continue;
        }
        let rel_s = abs_s.max(vp_byte_start) - vp_byte_start;
        let rel_e = abs_e.min(vp_byte_end) - vp_byte_start;
        let rel_s = rel_s.max(prev_end);
        if rel_s >= rel_e
            || rel_e > viewport_text.len()
            || !viewport_text.is_char_boundary(rel_s)
            || !viewport_text.is_char_boundary(rel_e)
        {
            continue;
        }
        tokens.push(Token {
            start: rel_s,
            end: rel_e,
            category,
        });
        prev_end = rel_e;
    }
    tokens
}

fn flatten_outline_nodes<'a>(nodes: &'a [OutlineNode], out: &mut Vec<&'a OutlineNode>) {
    for node in nodes {
        out.push(node);
        flatten_outline_nodes(&node.children, out);
    }
}

fn minimal_utf8_edit(old: &str, new: &str) -> TextEditSpec {
    let ob = old.as_bytes();
    let nb = new.as_bytes();
    let max_prefix = ob.len().min(nb.len());
    let mut prefix = 0usize;
    while prefix < max_prefix && ob[prefix] == nb[prefix] {
        prefix += 1;
    }
    while prefix > 0 && (!old.is_char_boundary(prefix) || !new.is_char_boundary(prefix)) {
        prefix -= 1;
    }
    let max_suffix = (ob.len() - prefix).min(nb.len() - prefix);
    let mut suffix = 0usize;
    while suffix < max_suffix && ob[ob.len() - 1 - suffix] == nb[nb.len() - 1 - suffix] {
        suffix += 1;
    }
    while suffix > 0
        && (!old.is_char_boundary(ob.len() - suffix) || !new.is_char_boundary(nb.len() - suffix))
    {
        suffix -= 1;
    }
    TextEditSpec {
        start: prefix as u64,
        end: (ob.len() - suffix) as u64,
        insert: new[prefix..nb.len() - suffix].to_string(),
    }
}

fn line_byte_offset(text: &str, line_0: usize) -> Option<usize> {
    if line_0 == 0 {
        return Some(0);
    }
    let mut cur_line = 0usize;
    for (idx, b) in text.bytes().enumerate() {
        if b == b'\n' {
            cur_line += 1;
            if cur_line == line_0 {
                return Some(idx + 1);
            }
        }
    }
    None
}

fn map_highlight_kind(kind: HighlightKind) -> Option<Category> {
    match kind {
        HighlightKind::Keyword => Some(Category::Keyword),
        HighlightKind::String => Some(Category::String),
        HighlightKind::Number => Some(Category::Number),
        HighlightKind::Comment => Some(Category::Comment),
        HighlightKind::Type => Some(Category::Type),
        HighlightKind::Function => Some(Category::Function),
        HighlightKind::Property | HighlightKind::Variable => Some(Category::Variable),
        HighlightKind::Operator | HighlightKind::Punctuation => Some(Category::Punctuation),
        HighlightKind::Constant => Some(Category::Constant),
        HighlightKind::Error => None,
    }
}

fn map_outline_kind_to_lsp(kind: OutlineKind) -> u32 {
    match kind {
        OutlineKind::Module | OutlineKind::Section | OutlineKind::Table => 2,
        OutlineKind::Class => 5,
        OutlineKind::Method => 6,
        OutlineKind::Property | OutlineKind::Key | OutlineKind::Tag => 7,
        OutlineKind::Field => 8,
        OutlineKind::Enum => 10,
        OutlineKind::Interface => 11,
        OutlineKind::Function => 12,
        OutlineKind::Variable => 13,
        OutlineKind::Struct => 23,
    }
}

fn outline_node_to_lsp_symbol(node: &OutlineNode) -> LspDocumentSymbol {
    let start_pos = LspPosition {
        line: node.line.saturating_sub(1) as u32,
        character: node.col.saturating_sub(1) as u32,
    };
    let end_pos = LspPosition {
        line: node.end_line.saturating_sub(1) as u32,
        character: node.end_col.saturating_sub(1) as u32,
    };
    let range = LspRange {
        start: start_pos,
        end: end_pos,
    };
    LspDocumentSymbol {
        name: node.name.clone(),
        detail: node.detail.clone(),
        kind: map_outline_kind_to_lsp(node.kind),
        range,
        selection_range: range,
        children: node.children.iter().map(outline_node_to_lsp_symbol).collect(),
    }
}
