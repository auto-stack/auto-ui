//! Host-side `ManagedStore` persistent cache for `PackageStateEngine` & `LivePackage`
//! (Design 76 §4.1 / PLAN-160).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use ace_av::age_component::LegacyWidgetAlias;
use ace_av::age_package::live_session::{
    compute_widget_package_cache_key, WidgetCacheStore, WidgetProgram,
    WIDGET_PROGRAM_CACHE_VERSION,
};
use ace_core::atom_text::Span;
use ace_core::source::age_component::ImportedStore;
use ace_core::source::age_package::{
    AgeMemberRow, AgeMessageVariant, AgePackageComponent, AgePackageDescription, AgeViewExit,
    AgeWidgetEvent, AgeWidgetProperty, AgeWidgetRef, AgeWidgetRefs, ForwardLiteral,
    AGE_PACKAGE_DOMAIN,
};
use ace_core::source::packages::PackageModuleInput;
use auto_ui_dialect::preferences::PreferenceBinding;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::file_directory::FileDirectoryBinding;
use super::file_mutation::FileMutationBinding;
use super::file_open::FileOpenBinding;
use super::live::LivePackage;
use super::RootNodeMeta;

const BRIDGE_CACHE_VERSION: &str = "au-bridge/v1";
const APP_FAST_CACHE_VERSION: &str = "au-app-fast/v1";

thread_local! {
    static APP_READ_WATCHER: RefCell<Option<BTreeSet<PathBuf>>> = const { RefCell::new(None) };
}

pub(in crate::ui) struct AppReadGuard(bool);

pub(in crate::ui) fn begin_app_read_recording() -> AppReadGuard {
    let installed = APP_READ_WATCHER.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(BTreeSet::new());
            true
        } else {
            false
        }
    });
    AppReadGuard(installed)
}

impl AppReadGuard {
    pub(in crate::ui) fn finish(mut self) -> BTreeSet<PathBuf> {
        let out = if self.0 {
            APP_READ_WATCHER.with(|cell| cell.borrow_mut().take()).unwrap_or_default()
        } else {
            BTreeSet::new()
        };
        self.0 = false;
        out
    }
}

impl Drop for AppReadGuard {
    fn drop(&mut self) {
        if self.0 {
            APP_READ_WATCHER.with(|cell| {
                *cell.borrow_mut() = None;
            });
            self.0 = false;
        }
    }
}

pub(in crate::ui) fn record_watched_file(path: &Path) {
    APP_READ_WATCHER.with(|cell| {
        if let Some(set) = cell.borrow_mut().as_mut() {
            let normalized = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            set.insert(normalized);
        }
    });
}

pub(in crate::ui) fn read_watched_string(path: impl AsRef<Path>) -> std::io::Result<String> {
    let p = path.as_ref();
    let content = std::fs::read_to_string(p)?;
    record_watched_file(p);
    Ok(content)
}

pub(in crate::ui) struct RestoredBridge {
    pub(super) pkg_key: String,
    pub(super) restore_verify_ms: u64,
    pub(super) entry_node: usize,
    pub(super) event_anchor: Span,
    pub(super) message_spans: BTreeMap<String, Span>,
    pub(super) message_arities: BTreeMap<String, usize>,
    pub(super) timers: Vec<(u64, String)>,
    pub(super) file_directory: Option<FileDirectoryBinding>,
    pub(super) file_mutation: Option<FileMutationBinding>,
    pub(super) file_open: Option<FileOpenBinding>,
    pub(super) preferences: Vec<PreferenceBinding>,
    pub(super) todo_reply: Option<String>,
    pub(super) live_package: Arc<LivePackage>,
    pub(super) root_meta: RootNodeMeta,
}

impl RestoredBridge {
    /// A page revisit gets its own child-forward mailbox. Only its fully
    /// verified eager program is shared across mounts in this window.
    pub(in crate::ui) fn fresh_mount(&self) -> Self {
        let (program, desc, refs, root, timers, children) = self.live_package.cache_parts();
        let live = LivePackage::from_cached(
            desc.clone(), refs.clone(), Arc::clone(program), root, timers, children,
        );
        Self {
            pkg_key: self.pkg_key.clone(),
            restore_verify_ms: self.restore_verify_ms,
            entry_node: self.entry_node,
            event_anchor: self.event_anchor,
            message_spans: self.message_spans.clone(),
            message_arities: self.message_arities.clone(),
            timers: self.timers.clone(),
            file_directory: self.file_directory.clone(),
            file_mutation: self.file_mutation.clone(),
            file_open: self.file_open.clone(),
            preferences: self.preferences.clone(),
            todo_reply: self.todo_reply.clone(),
            live_package: Arc::new(live),
            root_meta: self.root_meta.clone(),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct CachedBridgeMeta {
    bridge_version: String,
    entry_node: usize,
    event_anchor: (usize, usize),
    message_spans: Vec<(String, usize, usize)>,
    message_arities: Vec<(String, usize)>,
    timers: Vec<(u64, String)>,
    file_directory: Option<(String, usize, bool)>,
    file_mutation: Option<(String, usize)>,
    file_open: Option<(String, usize)>,
    preferences: Vec<(String, String, String)>,
    todo_reply: Option<String>,
    root_name: String,
    file_root: Option<String>,
    shortcuts: Vec<(String, String)>,
    actions_text: Option<String>,
    widget_initial_bools: Vec<(String, bool)>,
    literal_navigation_menu: bool,
    live_root: usize,
    live_timers: usize,
    live_children: bool,
    description: AgePackageDescriptionDto,
    widget_refs: Vec<((String, String), Vec<AgeWidgetRefDto>)>,
}

#[derive(Serialize, Deserialize)]
struct AgePackageDescriptionDto {
    grammar_id: String,
    accept_legacy_widget: bool,
    entry: String,
    components: Vec<AgePackageComponentDto>,
}

#[derive(Serialize, Deserialize)]
struct AgePackageComponentDto {
    name: String,
    head_span: (usize, usize),
    legacy_widget: bool,
    fields: Vec<(String, String)>,
    imported_stores: Vec<(String, String, Vec<String>)>,
    handler_msgs: Vec<String>,
    checked_handler_symbols: Vec<(String, String)>,
    handler_forwards: Vec<(String, String, Vec<ForwardLiteralDto>)>,
    emits_outbound: bool,
    has_watches: bool,
    requests_focus: bool,
    requests_navigation: bool,
    messages: Vec<AgeMessageVariantDto>,
    members: Vec<AgeMemberRowDto>,
    public: bool,
    initialized: bool,
    params: Vec<(String, String)>,
    message_set_name: Option<String>,
    module: String,
    exit: AgeViewExitDto,
}

#[derive(Serialize, Deserialize)]
struct AgeMessageVariantDto {
    name: String,
    payload: Vec<String>,
    span: (usize, usize),
}

#[derive(Serialize, Deserialize)]
struct AgeMemberRowDto {
    role: String,
    name: String,
    text: Option<String>,
    num: Option<i64>,
    sources: Vec<String>,
    source_spans: Vec<(usize, usize)>,
    span: (usize, usize),
}

#[derive(Serialize, Deserialize)]
enum ForwardLiteralDto {
    Str(String),
    Int(i32),
    Bool(bool),
}

#[derive(Serialize, Deserialize)]
enum AgeViewExitDto {
    View,
    View2d,
    View3d,
    ViewPortrait,
    ViewWidget,
}

#[derive(Serialize, Deserialize)]
struct AgeWidgetRefDto {
    module: String,
    node: String,
    authored_node: String,
    span: (usize, usize),
    properties: Vec<AgeWidgetPropertyDto>,
    events: Vec<(String, String)>,
}

#[derive(Serialize, Deserialize)]
enum AgeWidgetPropertyDto {
    Value {
        name: String,
        module: String,
        evaluators: Vec<String>,
        authored_default: bool,
        runtime_evaluator: Option<String>,
    },
    ScopedValue {
        name: String,
        checker: String,
        span: (usize, usize),
    },
    Message {
        name: String,
        target: String,
        payload: Vec<String>,
    },
}

fn cache_diag_enabled() -> bool {
    std::env::var_os("AUTO_AV_CACHE_DIAG").is_some()
}

pub(in crate::ui) fn resolve_cache_dir() -> Option<PathBuf> {
    if std::env::var("AUTO_AV_CACHE")
        .ok()
        .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"))
    {
        return None;
    }
    if let Some(explicit) = std::env::var_os("AUTO_AV_CACHE_DIR") {
        let path = PathBuf::from(explicit);
        if !path.as_os_str().is_empty() {
            return Some(path);
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let p = PathBuf::from(local);
        if !p.as_os_str().is_empty() {
            return Some(p.join("auto-lang").join("ace-widget-cache"));
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME") {
        let p = PathBuf::from(xdg);
        if !p.as_os_str().is_empty() {
            return Some(p.join("auto-lang").join("ace-widget-cache"));
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let p = PathBuf::from(home);
        if !p.as_os_str().is_empty() {
            return Some(p.join(".cache").join("auto-lang").join("ace-widget-cache"));
        }
    }
    Some(std::env::temp_dir().join("ace-widget-cache"))
}

// Count source modules at the bridge boundary. Even four input modules can
// expand to hundreds of compiled units. Leave small packages on the fast path.
fn schedule_cold_compile(modules: usize, rq_client: bool) -> bool {
    rq_client && modules >= 4
}

/// Avoid concurrent scratch peaks in cold RQ clients. The OS also releases
/// the lock if a client exits in the middle of compilation.
pub(super) fn cold_compile_permit(dir: &Path, units: usize) -> Option<std::fs::File> {
    if !schedule_cold_compile(units, std::env::var_os("AUTO_OS_RQ_ENDPOINT").is_some()) {
        return None;
    }
    acquire_compile_permit(dir, units, std::time::Duration::from_secs(3))
}

fn acquire_compile_permit(
    dir: &Path,
    units: usize,
    budget: std::time::Duration,
) -> Option<std::fs::File> {
    let locks = dir.join("app-fast-v1");
    std::fs::create_dir_all(&locks).ok()?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(locks.join("rq-compile.lock"))
        .ok()?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => {
                if cache_diag_enabled() {
                    eprintln!("[rq-compile] pid={} input_modules={units} wait_ms={}",
                        std::process::id(), start.elapsed().as_millis());
                }
                return Some(file);
            }
            Err(std::fs::TryLockError::WouldBlock) if start.elapsed() < budget => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            // A read-only cache, slow peer or unsupported lock must never
            // prevent opening the application.
            Err(_) => return None,
        }
    }
}

pub(super) fn package_cache_key(
    units: &[PackageModuleInput],
    entry: &str,
    alias: LegacyWidgetAlias,
    capabilities: &[String],
) -> String {
    let alias_tag = if alias.is_accept() { "Accept" } else { "Reject" };
    let provider_labels: Vec<Option<(String, &str)>> = units
        .iter()
        .map(|u| {
            u.provider
                .as_ref()
                .map(|p| (format!("{:?}", p.kind), p.source.as_str()))
        })
        .collect();
    let borrowed: Vec<(&str, &str, &str, &str, Option<(&str, &str)>)> = units
        .iter()
        .zip(provider_labels.iter())
        .map(|(u, p)| {
            (
                u.package.as_str(),
                u.version.as_str(),
                u.id.as_str(),
                u.source.as_str(),
                p.as_ref().map(|(k, s)| (k.as_str(), *s)),
            )
        })
        .collect();
    let mut caps_with_bridge = capabilities.to_vec();
    caps_with_bridge.push(format!("bridge:{BRIDGE_CACHE_VERSION}"));
    compute_widget_package_cache_key(entry, alias_tag, &caps_with_bridge, &borrowed)
}

/// Cache only the indices of active source imports. A hit still runs the
/// package resolver, reads current dependency files and checks their versions.
/// In particular no directory, file path or source text comes from this cache.
pub(in crate::ui) fn active_project_imports(
    cache_dir: Option<&Path>,
    unit: &PackageModuleInput,
    relevant: &[PackageModuleInput],
    capabilities: &[String],
    scanned: &[auto_host_runtime::use_scanner::UseStatement],
    project: impl FnOnce() -> Option<Vec<Vec<String>>>,
) -> Option<Vec<Vec<String>>> {
    let Some(dir) = cache_dir.filter(|_| !relevant.iter().any(|u| u.source.contains("Env"))) else {
        return project();
    };
    // The scanner deduplicates by module, so two use statements for
    // different symbols of one module share an index.
    let candidates: Vec<Vec<String>> = scanned.iter()
        .map(|import| import.module.split('.').map(str::to_owned).collect::<Vec<_>>())
        .filter(|path| path.iter().all(|segment| {
            !segment.is_empty() && segment.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
        }))
        .collect();
    if candidates.is_empty() {
        return project();
    }
    let entry = format!("project-modules/v1/{}::{}", unit.package, unit.id);
    let key = package_cache_key(relevant, &entry, LegacyWidgetAlias::Accept, capabilities);
    let path = dir.join("project-imports").join(format!("{key}.json"));
    let checksum = |indices: &[usize]| {
        sha256_hex(&serde_json::to_vec(&(&key, &candidates, indices)).expect("string and index list"))
    };
    let restore = || {
        let bytes = std::fs::read(&path).ok()?;
        let (digest, indices): (String, Vec<usize>) = serde_json::from_slice(&bytes).ok()?;
        if checksum(&indices) != digest {
            return None;
        }
        indices.iter().map(|&i| candidates.get(i).cloned()).collect::<Option<Vec<_>>>()
    };
    if let Some(imports) = restore() {
        if cache_diag_enabled() {
            eprintln!("[ace-cache] IMPORTS-HIT entry={entry} count={}", imports.len());
        }
        return Some(imports);
    }
    let started = std::time::Instant::now();
    let imports = project()?;
    if cache_diag_enabled() {
        eprintln!("[ace-cache] IMPORTS-MISS entry={entry} count={} ms={}", imports.len(), started.elapsed().as_millis());
    }
    let indices: Option<Vec<_>> = imports.iter()
        .map(|path| candidates.iter().position(|candidate| candidate == path)).collect();
    if let Some(indices) = indices {
        if let Ok(bytes) = serde_json::to_vec(&(checksum(&indices), indices)) {
            let _ = std::fs::create_dir_all(dir.join("project-imports"));
            // Competing writers compute identical bytes. Incomplete writes
            // or corrupt entries are harmless misses on the next read.
            let _ = std::fs::write(path, bytes);
        }
    }
    Some(imports)
}

fn description_to_dto(desc: &AgePackageDescription) -> AgePackageDescriptionDto {
    AgePackageDescriptionDto {
        grammar_id: desc.grammar_id.clone(),
        accept_legacy_widget: desc.alias.is_accept(),
        entry: desc.entry.clone(),
        components: desc
            .components
            .iter()
            .map(|c| AgePackageComponentDto {
                name: c.name.clone(),
                head_span: (c.head_span.start, c.head_span.end),
                legacy_widget: c.legacy_widget,
                fields: c.fields.clone(),
                imported_stores: c
                    .imported_stores
                    .iter()
                    .map(|s| (s.module.clone(), s.name.clone(), s.fields.clone()))
                    .collect(),
                handler_msgs: c.handler_msgs.clone(),
                checked_handler_symbols: c
                    .checked_handler_symbols
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
                handler_forwards: c
                    .handler_forwards
                    .iter()
                    .map(|(k, (target, lits))| {
                        (
                            k.clone(),
                            target.clone(),
                            lits.iter()
                                .map(|l| match l {
                                    ForwardLiteral::Str(s) => ForwardLiteralDto::Str(s.clone()),
                                    ForwardLiteral::Int(i) => ForwardLiteralDto::Int(*i),
                                    ForwardLiteral::Bool(b) => ForwardLiteralDto::Bool(*b),
                                })
                                .collect(),
                        )
                    })
                    .collect(),
                emits_outbound: c.emits_outbound,
                has_watches: c.has_watches,
                requests_focus: c.requests_focus,
                requests_navigation: c.requests_navigation,
                messages: c
                    .messages
                    .iter()
                    .map(|m| AgeMessageVariantDto {
                        name: m.name.clone(),
                        payload: m.payload.clone(),
                        span: (m.span.start, m.span.end),
                    })
                    .collect(),
                members: c
                    .members
                    .iter()
                    .map(|m| AgeMemberRowDto {
                        role: m.role.clone(),
                        name: m.name.clone(),
                        text: m.text.clone(),
                        num: m.num,
                        sources: m.sources.clone(),
                        source_spans: m.source_spans.iter().map(|s| (s.start, s.end)).collect(),
                        span: (m.span.start, m.span.end),
                    })
                    .collect(),
                public: c.public,
                initialized: c.initialized,
                params: c.params.clone(),
                message_set_name: c.message_set_name.clone(),
                module: c.module.clone(),
                exit: match c.exit {
                    AgeViewExit::View => AgeViewExitDto::View,
                    AgeViewExit::View2d => AgeViewExitDto::View2d,
                    AgeViewExit::View3d => AgeViewExitDto::View3d,
                    AgeViewExit::ViewPortrait => AgeViewExitDto::ViewPortrait,
                    AgeViewExit::ViewWidget => AgeViewExitDto::ViewWidget,
                },
            })
            .collect(),
    }
}

fn description_from_dto(dto: AgePackageDescriptionDto) -> AgePackageDescription {
    AgePackageDescription {
        domain: AGE_PACKAGE_DOMAIN,
        grammar_id: dto.grammar_id,
        alias: if dto.accept_legacy_widget {
            LegacyWidgetAlias::Accept
        } else {
            LegacyWidgetAlias::Reject
        },
        entry: dto.entry,
        components: dto
            .components
            .into_iter()
            .map(|c| AgePackageComponent {
                name: c.name,
                head_span: Span {
                    start: c.head_span.0,
                    end: c.head_span.1,
                },
                legacy_widget: c.legacy_widget,
                fields: c.fields,
                imported_stores: c
                    .imported_stores
                    .into_iter()
                    .map(|(module, name, fields)| ImportedStore {
                        module,
                        name,
                        fields,
                    })
                    .collect(),
                handler_msgs: c.handler_msgs,
                checked_handler_symbols: c.checked_handler_symbols.into_iter().collect(),
                handler_forwards: c
                    .handler_forwards
                    .into_iter()
                    .map(|(k, target, lits)| {
                        (
                            k,
                            (
                                target,
                                lits.into_iter()
                                    .map(|l| match l {
                                        ForwardLiteralDto::Str(s) => ForwardLiteral::Str(s),
                                        ForwardLiteralDto::Int(i) => ForwardLiteral::Int(i),
                                        ForwardLiteralDto::Bool(b) => ForwardLiteral::Bool(b),
                                    })
                                    .collect(),
                            ),
                        )
                    })
                    .collect(),
                emits_outbound: c.emits_outbound,
                has_watches: c.has_watches,
                requests_focus: c.requests_focus,
                requests_navigation: c.requests_navigation,
                messages: c
                    .messages
                    .into_iter()
                    .map(|m| AgeMessageVariant {
                        name: m.name,
                        payload: m.payload,
                        span: Span {
                            start: m.span.0,
                            end: m.span.1,
                        },
                    })
                    .collect(),
                members: c
                    .members
                    .into_iter()
                    .map(|m| AgeMemberRow {
                        role: m.role,
                        name: m.name,
                        value: None,
                        text: m.text,
                        num: m.num,
                        stmts: Vec::new(),
                        sources: m.sources,
                        source_spans: m
                            .source_spans
                            .into_iter()
                            .map(|(start, end)| Span { start, end })
                            .collect(),
                        span: Span { start: m.span.0, end: m.span.1 },
                    })
                    .collect(),
                design: Vec::new(),
                handler_assigns: Vec::new(),
                handler_stmts: Vec::new(),
                field_inits: Vec::new(),
                field_init_cpu: Vec::new(),
                public: c.public,
                initialized: c.initialized,
                params: c.params,
                refs: Vec::new(),
                resource_refs: Vec::new(),
                texts: Vec::new(),
                cond_spans: Vec::new(),
                exits: Vec::new(),
                text_exits: Vec::new(),
                named_views: Vec::new(),
                message_set_name: c.message_set_name,
                view_events: Vec::new(),
                handler_params: Vec::new(),
                module: c.module,
                exit: match c.exit {
                    AgeViewExitDto::View => AgeViewExit::View,
                    AgeViewExitDto::View2d => AgeViewExit::View2d,
                    AgeViewExitDto::View3d => AgeViewExit::View3d,
                    AgeViewExitDto::ViewPortrait => AgeViewExit::ViewPortrait,
                    AgeViewExitDto::ViewWidget => AgeViewExit::ViewWidget,
                },
                scene: Vec::new(),
                scene_values: Vec::new(),
            })
            .collect(),
        modules: Vec::new(),
        resources: Vec::new(),
    }
}

fn widget_refs_to_dto(
    refs: &AgeWidgetRefs,
) -> Vec<((String, String), Vec<AgeWidgetRefDto>)> {
    refs.iter()
        .map(|(k, sites)| {
            (
                k.clone(),
                sites
                    .iter()
                    .map(|s| AgeWidgetRefDto {
                        module: s.module.clone(),
                        node: s.node.clone(),
                        authored_node: s.authored_node.clone(),
                        span: (s.span.start, s.span.end),
                        properties: s
                            .properties
                            .iter()
                            .map(|p| match p {
                                AgeWidgetProperty::Value {
                                    name,
                                    module,
                                    evaluators,
                                    authored_default,
                                    runtime_evaluator,
                                } => AgeWidgetPropertyDto::Value {
                                    name: name.clone(),
                                    module: module.clone(),
                                    evaluators: evaluators.clone(),
                                    authored_default: *authored_default,
                                    runtime_evaluator: runtime_evaluator.clone(),
                                },
                                AgeWidgetProperty::ScopedValue { name, checker, span } => {
                                    AgeWidgetPropertyDto::ScopedValue {
                                        name: name.clone(),
                                        checker: checker.clone(),
                                        span: (span.start, span.end),
                                    }
                                }
                                AgeWidgetProperty::Message { name, target, payload } => {
                                    AgeWidgetPropertyDto::Message {
                                        name: name.clone(),
                                        target: target.clone(),
                                        payload: payload.clone(),
                                    }
                                }
                            })
                            .collect(),
                        events: s
                            .events
                            .iter()
                            .map(|e| (e.name.clone(), e.target.clone()))
                            .collect(),
                    })
                    .collect(),
            )
        })
        .collect()
}

fn widget_refs_from_dto(
    items: Vec<((String, String), Vec<AgeWidgetRefDto>)>,
) -> AgeWidgetRefs {
    items
        .into_iter()
        .map(|(k, sites)| {
            (
                k,
                sites
                    .into_iter()
                    .map(|s| AgeWidgetRef {
                        module: s.module,
                        node: s.node,
                        authored_node: s.authored_node,
                        span: Span {
                            start: s.span.0,
                            end: s.span.1,
                        },
                        properties: s
                            .properties
                            .into_iter()
                            .map(|p| match p {
                                AgeWidgetPropertyDto::Value {
                                    name,
                                    module,
                                    evaluators,
                                    authored_default,
                                    runtime_evaluator,
                                } => AgeWidgetProperty::Value {
                                    name,
                                    module,
                                    evaluators,
                                    authored_default,
                                    runtime_evaluator,
                                },
                                AgeWidgetPropertyDto::ScopedValue { name, checker, span } => {
                                    AgeWidgetProperty::ScopedValue {
                                        name,
                                        checker,
                                        span: Span {
                                            start: span.0,
                                            end: span.1,
                                        },
                                    }
                                }
                                AgeWidgetPropertyDto::Message { name, target, payload } => {
                                    AgeWidgetProperty::Message {
                                        name,
                                        target,
                                        payload,
                                    }
                                }
                            })
                            .collect(),
                        events: s
                            .events
                            .into_iter()
                            .map(|(name, target)| AgeWidgetEvent { name, target })
                            .collect(),
                    })
                    .collect(),
            )
        })
        .collect()
}

pub(super) fn try_restore_bridge_at(
    dir: &Path,
    units: &[PackageModuleInput],
    entry: &str,
    alias: LegacyWidgetAlias,
    capabilities: &[String],
) -> Option<RestoredBridge> {
    let pkg_key = package_cache_key(units, entry, alias, capabilities);
    try_restore_bridge_by_key(dir, &pkg_key, entry, true)
}

pub(in crate::ui) fn restore_eager_by_key(
    dir: &Path, key: &str, entry: &str,
) -> Result<RestoredBridge, String> {
    let restored = try_restore_bridge_by_key(dir, key, entry, true)
        .ok_or_else(|| format!("ace.prepared: missing or inadmissible package for {entry}"))?;
    if restored.live_package.lazy_stats().is_some() {
        return Err(format!("ace.prepared: lazy program for {entry}"));
    }
    Ok(restored)
}

pub(super) fn try_restore_bridge_by_key(
    dir: &Path,
    pkg_key: &str,
    entry: &str,
    emit_diag: bool,
) -> Option<RestoredBridge> {
    let total_start = Instant::now();
    let store = match WidgetCacheStore::open(dir) {
        Ok(store) => store,
        Err(error) => {
            if cache_diag_enabled() {
                eprintln!("[ace-cache] open store failed ({}): {error}", dir.display());
            }
            return None;
        }
    };
    let (program, extra_meta, stats) = WidgetProgram::restore_from_cache_or_miss(&store, pkg_key)?;
    let Some(meta_bytes) = extra_meta else {
        if cache_diag_enabled() {
            eprintln!("[ace-cache] manifest missing bridge extra_meta for `{entry}`");
        }
        return None;
    };
    let meta: CachedBridgeMeta = match serde_json::from_slice(&meta_bytes) {
        Ok(meta) => meta,
        Err(error) => {
            if cache_diag_enabled() {
                eprintln!("[ace-cache] decode bridge meta failed: {error}");
            }
            return None;
        }
    };
    if meta.bridge_version != BRIDGE_CACHE_VERSION || meta.literal_navigation_menu {
        return None;
    }

    let description = description_from_dto(meta.description);
    let widget_refs = widget_refs_from_dto(meta.widget_refs);
    let live_package = Arc::new(LivePackage::from_cached(
        description,
        widget_refs,
        program,
        meta.live_root,
        meta.live_timers,
        meta.live_children,
    ));

    let root_meta = RootNodeMeta {
        name: meta.root_name,
        file_root: meta.file_root,
        shortcuts: meta.shortcuts.into_iter().collect(),
        actions: meta
            .actions_text
            .as_deref()
            .map(crate::ui::ace_actions::parse)
            .unwrap_or_default(),
        widget_initial_bools: meta.widget_initial_bools.into_iter().collect(),
        literal_navigation_menu: false,
        view_items: Vec::new(),
    };

    if emit_diag && cache_diag_enabled() {
        let lazy_stubs = live_package.lazy_stats().map_or(0, |s| s.lazy_stubs);
        eprintln!(
            "[ace-cache] HIT entry={} units={} lazy_stubs={} restore_verify_ms={} total_ms={} dir={}",
            entry,
            stats.units_restored,
            lazy_stubs,
            stats.restore_verify_ms,
            total_start.elapsed().as_millis(),
            dir.display(),
        );
    }

    Some(RestoredBridge {
        pkg_key: pkg_key.to_owned(),
        restore_verify_ms: stats.restore_verify_ms,
        entry_node: meta.entry_node,
        event_anchor: Span {
            start: meta.event_anchor.0,
            end: meta.event_anchor.1,
        },
        message_spans: meta
            .message_spans
            .into_iter()
            .map(|(k, s, e)| (k, Span { start: s, end: e }))
            .collect(),
        message_arities: meta.message_arities.into_iter().collect(),
        timers: meta.timers,
        file_directory: meta
            .file_directory
            .map(|(reply, anchor, ext)| FileDirectoryBinding::from_cached(reply, anchor, ext)),
        file_mutation: meta
            .file_mutation
            .map(|(reply, anchor)| FileMutationBinding::from_cached(reply, anchor)),
        file_open: meta
            .file_open
            .map(|(reply, anchor)| FileOpenBinding::from_cached(reply, anchor)),
        preferences: meta
            .preferences
            .into_iter()
            .map(|(key, field, restore)| PreferenceBinding {
                key,
                field,
                restore,
            })
            .collect(),
        todo_reply: meta.todo_reply,
        live_package,
        root_meta,
    })
}

pub(super) struct SaveBridgeInput<'a> {
    pub(super) units: &'a [PackageModuleInput],
    pub(super) entry: &'a str,
    pub(super) alias: LegacyWidgetAlias,
    pub(super) capabilities: &'a [String],
    pub(super) entry_node: usize,
    pub(super) event_anchor: Span,
    pub(super) message_spans: &'a BTreeMap<String, Span>,
    pub(super) message_arities: &'a BTreeMap<String, usize>,
    pub(super) timers: &'a [(u64, String)],
    pub(super) file_directory: Option<&'a FileDirectoryBinding>,
    pub(super) file_mutation: Option<&'a FileMutationBinding>,
    pub(super) file_open: Option<&'a FileOpenBinding>,
    pub(super) preferences: &'a [PreferenceBinding],
    pub(super) todo_reply: Option<&'a str>,
    pub(super) actions_text: Option<&'a str>,
    pub(super) root_meta: &'a RootNodeMeta,
    pub(super) live: &'a LivePackage,
    pub(super) compile_ms: u64,
}

pub(super) fn save_bridge_at(dir: &Path, input: SaveBridgeInput<'_>) -> Option<String> {
    if input.root_meta.literal_navigation_menu {
        return None;
    }
    let store = match WidgetCacheStore::open(dir) {
        Ok(store) => store,
        Err(error) => {
            if cache_diag_enabled() {
                eprintln!("[ace-cache] open store for save failed ({}): {error}", dir.display());
            }
            return None;
        }
    };
    let pkg_key = package_cache_key(input.units, input.entry, input.alias, input.capabilities);
    let (program, description, widget_refs, live_root, live_timers, live_children) =
        input.live.cache_parts();
    let meta = CachedBridgeMeta {
        bridge_version: BRIDGE_CACHE_VERSION.to_owned(),
        entry_node: input.entry_node,
        event_anchor: (input.event_anchor.start, input.event_anchor.end),
        message_spans: input
            .message_spans
            .iter()
            .map(|(k, s)| (k.clone(), s.start, s.end))
            .collect(),
        message_arities: input
            .message_arities
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect(),
        timers: input.timers.to_vec(),
        file_directory: input.file_directory.map(|b| {
            let (reply, anchor, ext) = b.cache_parts();
            (reply.to_owned(), anchor, ext)
        }),
        file_mutation: input.file_mutation.map(|b| {
            let (reply, anchor) = b.cache_parts();
            (reply.to_owned(), anchor)
        }),
        file_open: input.file_open.map(|b| {
            let (reply, anchor) = b.cache_parts();
            (reply.to_owned(), anchor)
        }),
        preferences: input
            .preferences
            .iter()
            .map(|p| (p.key.clone(), p.field.clone(), p.restore.clone()))
            .collect(),
        todo_reply: input.todo_reply.map(str::to_owned),
        root_name: input.root_meta.name.clone(),
        file_root: input.root_meta.file_root.clone(),
        shortcuts: input
            .root_meta
            .shortcuts
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        actions_text: input.actions_text.map(str::to_owned),
        widget_initial_bools: input
            .root_meta
            .widget_initial_bools
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect(),
        literal_navigation_menu: input.root_meta.literal_navigation_menu,
        live_root,
        live_timers,
        live_children,
        description: description_to_dto(description),
        widget_refs: widget_refs_to_dto(widget_refs),
    };
    let Ok(meta_bytes) = serde_json::to_vec(&meta) else {
        return None;
    };
    match program.save_to_cache(&store, &pkg_key, Some(&meta_bytes)) {
        Ok(stats) => {
            if cache_diag_enabled() {
                eprintln!(
                    "[ace-cache] MISS entry={} compile_ms={} units={} written={} reused={} encode_ms={} store_ms={} dir={}",
                    input.entry,
                    input.compile_ms,
                    stats.units_total,
                    stats.units_written,
                    stats.units_reused,
                    stats.encode_ms,
                    stats.store_ms,
                    dir.display(),
                );
            }
            Some(pkg_key)
        }
        Err(error) => {
            if cache_diag_enabled() {
                eprintln!("[ace-cache] save failed for `{}`: {error}", input.entry);
            }
            None
        }
    }
}

#[derive(Serialize, Deserialize)]
struct AppFastManifest {
    format_version: String,
    entry: String,
    pkg_key: String,
    backend_entry: Option<String>,
    front_modules: Vec<String>,
    back_files: Vec<String>,
    watched_files: Vec<(String, String)>,
}

pub(in crate::ui) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn canonical_path_string(path: &Path) -> String {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    canonical.to_string_lossy().into_owned()
}

fn normalize_path_list(paths: &[PathBuf]) -> Vec<String> {
    let mut items: Vec<String> = paths.iter().map(|p| canonical_path_string(p)).collect();
    items.sort();
    items.dedup();
    items
}

pub(in crate::ui) fn compute_app_fast_key(app_at: &Path, rewrite_probe: &str) -> String {
    let mut hasher = Sha256::new();
    for part in [
        APP_FAST_CACHE_VERSION,
        BRIDGE_CACHE_VERSION,
        WIDGET_PROGRAM_CACHE_VERSION,
        &canonical_path_string(app_at),
        rewrite_probe,
    ] {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    sha256_hex(&hasher.finalize())
}

fn app_fast_manifest_path(dir: &Path, app_at: &Path, rewrite_probe: &str) -> PathBuf {
    let key = compute_app_fast_key(app_at, rewrite_probe);
    dir.join("app-fast-v1").join(format!("{key}.json"))
}

pub(in crate::ui) fn try_restore_app_fast_at(
    dir: &Path,
    app_at: &Path,
    rewrite_probe: &str,
    front_modules: &[PathBuf],
    back_files: &[PathBuf],
) -> Option<(RestoredBridge, Option<PathBuf>)> {
    let total_start = Instant::now();
    let manifest_path = app_fast_manifest_path(dir, app_at, rewrite_probe);
    let bytes = std::fs::read(&manifest_path).ok()?;
    let manifest: AppFastManifest = serde_json::from_slice(&bytes).ok()?;
    if manifest.format_version != APP_FAST_CACHE_VERSION {
        return None;
    }
    if normalize_path_list(front_modules) != manifest.front_modules
        || normalize_path_list(back_files) != manifest.back_files
    {
        return None;
    }
    if let Some(backend) = manifest.backend_entry.as_deref() {
        if !Path::new(backend).is_file() {
            return None;
        }
    }
    let hash_start = Instant::now();
    for (path_str, expected_hex) in &manifest.watched_files {
        let Ok(file_bytes) = std::fs::read(path_str) else {
            return None;
        };
        if sha256_hex(&file_bytes) != *expected_hex {
            return None;
        }
    }
    let hash_ms = hash_start.elapsed().as_millis();
    let restored = try_restore_bridge_by_key(dir, &manifest.pkg_key, &manifest.entry, false)?;
    if cache_diag_enabled() {
        let lazy_stubs = restored.live_package.lazy_stats().map_or(0, |s| s.lazy_stubs);
        eprintln!(
            "[ace-cache] FAST-HIT app={} watched_files={} lazy_stubs={} hash_ms={} verify_ms={} total_ms={} dir={}",
            app_at.display(),
            manifest.watched_files.len(),
            lazy_stubs,
            hash_ms,
            restored.restore_verify_ms,
            total_start.elapsed().as_millis(),
            dir.display(),
        );
    }
    let backend = manifest.backend_entry.map(PathBuf::from);
    Some((restored, backend))
}

#[allow(clippy::too_many_arguments)]
pub(in crate::ui) fn save_app_fast_at(
    dir: &Path,
    app_at: &Path,
    rewrite_probe: &str,
    entry: &str,
    pkg_key: &str,
    backend_entry: Option<&Path>,
    front_modules: &[PathBuf],
    back_files: &[PathBuf],
    watched_paths: &BTreeSet<PathBuf>,
) {
    let mut all_paths: BTreeSet<PathBuf> = watched_paths.clone();
    all_paths.insert(std::fs::canonicalize(app_at).unwrap_or_else(|_| app_at.to_path_buf()));
    let pac_at = crate::ui::ace_source_prep::project_root_of(app_at).join("pac.at");
    if pac_at.is_file() {
        all_paths.insert(std::fs::canonicalize(&pac_at).unwrap_or(pac_at));
    }
    for p in front_modules.iter().chain(back_files.iter()) {
        if p.is_file() {
            all_paths.insert(std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()));
        }
    }
    if let Some(backend) = backend_entry {
        if backend.is_file() {
            all_paths.insert(std::fs::canonicalize(backend).unwrap_or_else(|_| backend.to_path_buf()));
        }
    }

    let mut hashed = BTreeMap::<String, String>::new();
    for p in all_paths {
        let canonical = canonical_path_string(&p);
        let Ok(file_bytes) = std::fs::read(&canonical) else {
            return;
        };
        hashed.insert(canonical, sha256_hex(&file_bytes));
    }

    let manifest = AppFastManifest {
        format_version: APP_FAST_CACHE_VERSION.to_owned(),
        entry: entry.to_owned(),
        pkg_key: pkg_key.to_owned(),
        backend_entry: backend_entry.map(canonical_path_string),
        front_modules: normalize_path_list(front_modules),
        back_files: normalize_path_list(back_files),
        watched_files: hashed.into_iter().collect(),
    };
    let Ok(bytes) = serde_json::to_vec(&manifest) else {
        return;
    };
    let manifest_path = app_fast_manifest_path(dir, app_at, rewrite_probe);
    let Some(parent) = manifest_path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let tmp_path = parent.join(format!(
        "{}.tmp.{}",
        manifest_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("fast"),
        std::process::id()
    ));
    if std::fs::write(&tmp_path, &bytes).is_err() {
        let _ = std::fs::remove_file(&tmp_path);
        return;
    }
    if std::fs::rename(&tmp_path, &manifest_path).is_err() {
        let _ = std::fs::remove_file(&manifest_path);
        if std::fs::rename(&tmp_path, &manifest_path).is_err() {
            let _ = std::fs::remove_file(&tmp_path);
            return;
        }
    }
    if cache_diag_enabled() {
        eprintln!(
            "[ace-cache] FAST-SAVE app={} watched_files={} pkg_key={}",
            app_at.display(),
            manifest.watched_files.len(),
            pkg_key
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::ace_package_bridge::PackageStateEngine;
    use ace_core::source::packages::PACKAGES_CAPABILITY;

    struct TempCacheDir(PathBuf);
    impl TempCacheDir {
        fn new(label: &str) -> Self {
            let uniq = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!("auto-ui-pkg-cache-test-{label}-{uniq}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempCacheDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn rq_cold_compile_permit_is_exclusive_bounded_and_released() {
        use std::time::Duration;
        let dir = TempCacheDir::new("rq-compile");
        let other = TempCacheDir::new("other");
        assert!(!schedule_cold_compile(3, true));
        assert!(schedule_cold_compile(4, true));
        assert!(!schedule_cold_compile(4, false));
        let first = acquire_compile_permit(&dir.0, 300, Duration::ZERO).unwrap();
        assert!(acquire_compile_permit(&dir.0, 300, Duration::ZERO).is_none());
        assert!(acquire_compile_permit(&other.0, 300, Duration::ZERO).is_some());
        drop(first);
        assert!(acquire_compile_permit(&dir.0, 300, Duration::ZERO).is_some());
    }

    fn sample_units(label: &str) -> Vec<PackageModuleInput> {
        let unit = |id: &str, source: &str| PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: id.into(),
            source: source.trim().into(),
            provider: None,
        };
        vec![
            unit(
                "app",
                &format!(
                    r#"
use child: Child
use counter_store: CounterStore
widget App {{
    msg {{ Increment }}
    model {{ var title str = "{label}" }}
    on {{
        .Increment -> {{ store.Increment() }}
    }}
    view {{
        col {{
            text f"root ${{.store.count}} ${{.title}}" {{}}
            Child {{}}
        }}
    }}
}}
"#
                ),
            ),
            unit(
                "child",
                r#"
use counter_store: CounterStore
widget Child {
    msg { Increment }
    model { var draft int = 0 }
    on {
        .Increment -> {
            .draft += 1
            store.Increment()
        }
    }
    view { text f"child ${.store.count} draft ${.draft}" {} }
}
"#,
            ),
            unit(
                "counter_store",
                r#"
store CounterStore {
    model { var count int = 0 }
    msg { Increment }
    on { .Increment -> { .count += 1 } }
}
"#,
            ),
        ]
    }

    #[test]
    fn active_project_modules_revalidate_source_scope_and_reject_bad_indices() {
        use auto_host_runtime::use_scanner::scan_use_statements;
        let dir = TempCacheDir::new("project-modules");
        let mut units = sample_units("hello");
        units[0].source.push_str("\nuse child: Another\nuse { package: widgets from \"./components\" }\n");
        let caps = [PACKAGES_CAPABILITY.to_string()];
        let read = |units: &[PackageModuleInput], project: fn() -> Option<Vec<Vec<String>>>| {
            let scanned = scan_use_statements(&units[0].source);
            active_project_imports(Some(&dir.0), &units[0], units, &caps, &scanned, project)
        };
        let project = || Some(vec![vec![String::from("child")]; 2]);
        assert_eq!(read(&units, project), project());
        assert_eq!(read(&units, || panic!("cache miss")), project());
        let path = std::fs::read_dir(dir.0.join("project-imports")).unwrap()
            .next().unwrap().unwrap().path();
        std::fs::write(&path, br#"["invalid",[99]]"#).unwrap();
        assert_eq!(read(&units, || None), None);
        assert_eq!(read(&units, project), project());
        units[1].source.push_str("\n// dependency changed");
        assert_eq!(read(&units, || None), None);
        units[0].source.push_str("\n// Env.track");
        assert_eq!(read(&units, project), project());
        assert_eq!(read(&units, || None), None);
    }

    #[test]
    fn bridge_cache_roundtrip_reuses_live_program_and_recovers_from_corruption() {
        let dir = TempCacheDir::new("bridge-roundtrip");
        let units = sample_units("hello");
        let live_caps = [PACKAGES_CAPABILITY.to_string(), "av.text.scan/1".to_string()];

        assert!(try_restore_bridge_at(
            &dir.0,
            &units,
            "app::app",
            LegacyWidgetAlias::Accept,
            &live_caps,
        )
        .is_none());

        let (mut cold_engine, cold_meta) = PackageStateEngine::new_with_root_in(
            units.clone(),
            "app::app",
            LegacyWidgetAlias::Accept,
            Some(&dir.0),
        )
        .unwrap();
        assert!(cold_engine.has_checked_view());
        assert_eq!(cold_meta.name, "App");

        cold_engine.mount("m1", Vec::new()).unwrap();
        cold_engine.dispatch("m1", "Increment").unwrap();
        let cold_snap = cold_engine.read_snapshot("m1").unwrap();
        let cold_frame = cold_engine.package_frame("m1").unwrap();

        // Warm restore must now hit cleanly and execute identically.
        let restored = try_restore_bridge_at(
            &dir.0,
            &units,
            "app::app",
            LegacyWidgetAlias::Accept,
            &live_caps,
        )
        .expect("prepared bridge");
        let second = restored.fresh_mount();
        assert!(!Arc::ptr_eq(&restored.live_package, &second.live_package));
        assert!(Arc::ptr_eq(
            restored.live_package.cache_parts().0,
            second.live_package.cache_parts().0,
        ));

        let (mut warm_engine, warm_meta) = PackageStateEngine::new_with_root_in(
            units.clone(),
            "app::app",
            LegacyWidgetAlias::Accept,
            Some(&dir.0),
        )
        .unwrap();
        assert_eq!(warm_meta.name, cold_meta.name);
        warm_engine.mount("m1", Vec::new()).unwrap();
        warm_engine.dispatch("m1", "Increment").unwrap();
        let warm_snap = warm_engine.read_snapshot("m1").unwrap();
        let warm_frame = warm_engine.package_frame("m1").unwrap();
        assert_eq!(warm_snap.texts, cold_snap.texts);
        assert_eq!(warm_snap.states, cold_snap.states);
        assert_eq!(format!("{:?}", warm_frame.view), format!("{:?}", cold_frame.view));

        // Corrupt a stored block under <dir>/blocks and verify fail-closed restore
        // falls back cleanly to cold recompilation without failing the engine.
        let mut corrupted = 0usize;
        let mut stack = vec![dir.0.join("blocks")];
        while let Some(path) = stack.pop() {
            if let Ok(entries) = std::fs::read_dir(&path) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if p.is_file() {
                        let mut bytes = std::fs::read(&p).unwrap();
                        if bytes.len() > 64 {
                            let idx = bytes.len() - 12;
                            bytes[idx] ^= 0xff;
                            std::fs::write(&p, bytes).unwrap();
                            corrupted += 1;
                        }
                    }
                }
            }
        }
        assert!(corrupted > 0);
        assert!(try_restore_bridge_at(
            &dir.0,
            &units,
            "app::app",
            LegacyWidgetAlias::Accept,
            &live_caps,
        )
        .is_none());

        let (mut healed_engine, _) = PackageStateEngine::new_with_root_in(
            units,
            "app::app",
            LegacyWidgetAlias::Accept,
            Some(&dir.0),
        )
        .unwrap();
        healed_engine.mount("m1", Vec::new()).unwrap();
        healed_engine.dispatch("m1", "Increment").unwrap();
        assert_eq!(healed_engine.read_snapshot("m1").unwrap().texts, cold_snap.texts);
    }
}
