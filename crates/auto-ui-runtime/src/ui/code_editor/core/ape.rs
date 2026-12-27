//! APE paints an overlay on the existing editor buffer. A package generation
//! never owns the buffer, caret, or undo stack.
use auto_ape::{
    require_capability, validate_action_edits, validate_commands, validate_diagnostics,
    ActionEditBatch, Catalog, Category, Command, CommandDescriptor, DiagnosticItem,
    ExtensionRegistry, OutlineItem, OutlineProvider, Package, PackageStore, Payload, Provider,
    Token, CAP_EDITOR_EDIT, COMMAND_POINT, MAX_DOCUMENT_BYTES, OUTLINE_POINT, SYNTAX_POINT,
};
use cosmic_text::{Attrs, AttrsList, Color, Cursor, Edit, FontSystem, Selection};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::CodeEditorCore;
use crate::ui::code_editor::theme::{CodeEditorTheme, Rgba};

pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(100);

pub(super) fn suffix(lang: &str) -> Option<&str> {
    lang.strip_prefix("ape:")
        .filter(|suffix| suffix.starts_with('.'))
}

#[derive(PartialEq, Eq, Clone)]
struct Stamp {
    generation: u64,
    revision: u64,
}

pub(super) struct Highlight {
    stamp: Stamp,
    language: String,
    tokens: Vec<Token>,
    line_starts: Vec<usize>,
}

enum ActiveProvider {
    Core(Provider),
    Outline(OutlineProvider),
    #[cfg(feature = "highlight-treesitter")]
    Treesitter(super::treesitter::ApeTreesitterProvider),
}

impl ActiveProvider {
    fn prepare(package: &Package, bytes: &[u8]) -> Result<Self, auto_ape::Error> {
        match package.point() {
            OUTLINE_POINT => Ok(Self::Outline(OutlineProvider::prepare(
                package.payload(),
                bytes,
            )?)),
            SYNTAX_POINT => match package.payload() {
                Payload::TreesitterQuery => {
                    #[cfg(feature = "highlight-treesitter")]
                    {
                        let parser = package.parser().ok_or_else(|| {
                            auto_ape::Error::Manifest("missing parser for treesitter_query".into())
                        })?;
                        let abi = package.parser_abi().ok_or_else(|| {
                            auto_ape::Error::Manifest(
                                "missing parser_abi for treesitter_query".into(),
                            )
                        })?;
                        Ok(Self::Treesitter(
                            super::treesitter::ApeTreesitterProvider::compile(
                                parser, abi, bytes,
                            )?,
                        ))
                    }
                    #[cfg(not(feature = "highlight-treesitter"))]
                    {
                        Err(auto_ape::Error::Compatibility(
                            "host tree-sitter feature not enabled".into(),
                        ))
                    }
                }
                payload => Ok(Self::Core(Provider::prepare(payload, bytes)?)),
            },
            other => Err(auto_ape::Error::Compatibility(format!(
                "unsupported extension point `{other}`"
            ))),
        }
    }

    fn highlight(&self, text: &str) -> Result<Vec<Token>, auto_ape::Error> {
        self.highlight_with_cancel(text, &AtomicBool::new(false))
    }

    fn highlight_with_cancel(
        &self,
        text: &str,
        cancel: &AtomicBool,
    ) -> Result<Vec<Token>, auto_ape::Error> {
        if cancel.load(Ordering::Acquire) {
            return Err(auto_ape::Error::Cancelled);
        }
        match self {
            Self::Core(provider) => provider.highlight_with_cancel(text, cancel),
            Self::Outline(_) => Err(auto_ape::Error::Compatibility(
                "outline provider cannot highlight".into(),
            )),
            #[cfg(feature = "highlight-treesitter")]
            Self::Treesitter(provider) => provider.highlight(text),
        }
    }

    fn outline(&self, text: &str) -> Result<Vec<OutlineItem>, auto_ape::Error> {
        match self {
            Self::Outline(provider) => provider.outline(text),
            _ => Err(auto_ape::Error::Compatibility(
                "syntax provider cannot produce outline".into(),
            )),
        }
    }
}

fn probe_text_for(package: &Package) -> &'static str {
    if package.point() == OUTLINE_POINT {
        return "# Heading\n## Sub\n";
    }
    match package.language() {
        "json" => "{}",
        "python" => "x = 1\n",
        _ => "é = true\n",
    }
}

fn registry_for_host(host_id: &str) -> ExtensionRegistry {
    match host_id {
        "autodown" => ExtensionRegistry::autodown_default(),
        "autoscape" => ExtensionRegistry::autoscape_default(),
        _ => ExtensionRegistry::autoedit_default(),
    }
}

/// Host-side package admission used by `PackageStore::apply_with`.
pub fn admit_package(package: &Package, bytes: &[u8]) -> Result<(), auto_ape::Error> {
    admit_package_for_host("autoedit", package, bytes)
}

/// Host-scoped package admission checking the host's `ExtensionRegistry` first.
pub fn admit_package_for_host(
    host_id: &str,
    package: &Package,
    bytes: &[u8],
) -> Result<(), auto_ape::Error> {
    registry_for_host(host_id).verify_package(host_id, package)?;
    match package.point() {
        COMMAND_POINT => {
            if package.payload() == Payload::Resource {
                let cmds: Vec<CommandDescriptor> = serde_json::from_slice(bytes)
                    .map_err(|err| auto_ape::Error::Resource(err.to_string()))?;
                validate_commands(&cmds)?;
            }
            return Ok(());
        }
        auto_ape::DIAGNOSTICS_POINT
        | auto_ape::ACTION_POINT
        | auto_ape::UI_SETTINGS_POINT
        | auto_ape::LANG_INTELLIGENCE_POINT => {
            if package.payload() == Payload::Resource {
                serde_json::from_slice::<serde_json::Value>(bytes)
                    .map_err(|err| auto_ape::Error::Resource(err.to_string()))?;
            }
            return Ok(());
        }
        auto_ape::LANG_LSP_POINT => {
            if package.payload() == Payload::Resource {
                let spec: auto_ape::LspServerSpec = serde_json::from_slice(bytes)
                    .map_err(|err| auto_ape::Error::Resource(err.to_string()))?;
                auto_ape::validate_lsp_server_spec(&spec, None, None)?;
            }
            return Ok(());
        }
        auto_ape::PROCESS_TASK_POINT => {
            auto_ape::validate_process_task_permissions(
                package.point(),
                package.payload(),
                package.permissions(),
            )?;
            auto_ape::parse_task_specs_resource(bytes)?;
            return Ok(());
        }
        auto_ape::UI_PANEL_POINT => {
            if package.payload() == Payload::Resource {
                let panel: auto_ape::PanelDescriptor = serde_json::from_slice(bytes)
                    .map_err(|err| auto_ape::Error::Resource(err.to_string()))?;
                auto_ape::validate_panel_descriptor(&panel, None)?;
            }
            return Ok(());
        }
        auto_ape::UI_EDITOR_TAB_POINT => {
            auto_ape::validate_editor_tab_permissions(
                package.point(),
                package.payload(),
                package.permissions(),
            )?;
            match package.payload() {
                Payload::Resource => {
                    let desc: auto_ape::TabDescriptor = serde_json::from_slice(bytes)
                        .map_err(|err| auto_ape::Error::Resource(err.to_string()))?;
                    auto_ape::validate_tab_descriptor(&desc, None)?;
                    if desc.view.is_none() {
                        return Err(auto_ape::Error::Resource(
                            "resource ui.editor_tab/v1 requires view".into(),
                        ));
                    }
                }
                Payload::Source | Payload::Abc => {
                    #[cfg(feature = "ape-av")]
                    {
                        auto_ape::EditorTabCodeRunner::prepare(package.payload(), bytes)?;
                    }
                    #[cfg(not(feature = "ape-av"))]
                    {
                        return Err(auto_ape::Error::Compatibility(
                            "AV provider not enabled".into(),
                        ));
                    }
                }
                Payload::TreesitterQuery => {
                    return Err(auto_ape::Error::Compatibility(package.point().to_string()));
                }
            }
            return Ok(());
        }
        auto_ape::UI_STATUS_POINT => {
            if package.payload() == Payload::Resource {
                let item: auto_ape::StatusItemDescriptor = serde_json::from_slice(bytes)
                    .map_err(|err| auto_ape::Error::Resource(err.to_string()))?;
                auto_ape::validate_status_item(&item, None)?;
            }
            return Ok(());
        }
        auto_ape::DIFF_FILTER_POINT => {
            auto_ape::validate_diff_permissions(
                package.point(),
                package.payload(),
                package.permissions(),
            )?;
            match package.payload() {
                Payload::Resource => {
                    auto_ape::parse_diff_filter_resource(bytes)?;
                }
                Payload::Source | Payload::Abc => {
                    #[cfg(feature = "ape-av")]
                    {
                        auto_ape::DiffFilterCodeRunner::prepare(package.payload(), bytes)?;
                    }
                    #[cfg(not(feature = "ape-av"))]
                    {
                        return Err(auto_ape::Error::Compatibility(
                            "AV provider not enabled".into(),
                        ));
                    }
                }
                Payload::TreesitterQuery => {
                    return Err(auto_ape::Error::Compatibility(package.point().to_string()));
                }
            }
            return Ok(());
        }
        auto_ape::DIFF_PROVIDER_POINT => {
            auto_ape::validate_diff_permissions(
                package.point(),
                package.payload(),
                package.permissions(),
            )?;
            match package.payload() {
                Payload::Source | Payload::Abc => {
                    #[cfg(feature = "ape-av")]
                    {
                        auto_ape::DiffProviderRunner::prepare(package.payload(), bytes)?;
                    }
                    #[cfg(not(feature = "ape-av"))]
                    {
                        return Err(auto_ape::Error::Compatibility(
                            "AV provider not enabled".into(),
                        ));
                    }
                }
                Payload::Resource | Payload::TreesitterQuery => {
                    return Err(auto_ape::Error::Compatibility(package.point().to_string()));
                }
            }
            return Ok(());
        }
        auto_ape::SYNTAX_V2_POINT => {
            auto_ape::validate_editor_view_permissions(
                package.point(),
                package.payload(),
                package.permissions(),
            )?;
            #[cfg(not(feature = "ape-av"))]
            if matches!(package.payload(), Payload::Source | Payload::Abc) {
                return Err(auto_ape::Error::Compatibility(
                    "AV provider not enabled".into(),
                ));
            }
            auto_ape::ViewportSyntaxProvider::prepare(package.payload(), bytes)?;
            return Ok(());
        }
        auto_ape::FOLDING_POINT => {
            auto_ape::validate_editor_view_permissions(
                package.point(),
                package.payload(),
                package.permissions(),
            )?;
            #[cfg(not(feature = "ape-av"))]
            if matches!(package.payload(), Payload::Source | Payload::Abc) {
                return Err(auto_ape::Error::Compatibility(
                    "AV provider not enabled".into(),
                ));
            }
            auto_ape::FoldingProvider::prepare(package.payload(), bytes)?;
            return Ok(());
        }
        auto_ape::DECORATION_POINT => {
            auto_ape::validate_editor_view_permissions(
                package.point(),
                package.payload(),
                package.permissions(),
            )?;
            #[cfg(not(feature = "ape-av"))]
            if matches!(package.payload(), Payload::Source | Payload::Abc) {
                return Err(auto_ape::Error::Compatibility(
                    "AV provider not enabled".into(),
                ));
            }
            auto_ape::DecorationProvider::prepare(package.payload(), bytes)?;
            return Ok(());
        }
        _ => {}
    }
    let provider = ActiveProvider::prepare(package, bytes)?;
    match package.point() {
        OUTLINE_POINT => {
            provider.outline(probe_text_for(package))?;
        }
        _ => {
            provider.highlight(probe_text_for(package))?;
        }
    }
    Ok(())
}

/// Manage a local APE catalog with full host parser & query admission.
pub fn manage_catalog_cli(args: &[String]) -> Result<String, auto_ape::Error> {
    let (host_id, rest) = match args {
        [flag, host, tail @ ..] if flag == "--host" => (Some(host.as_str()), tail),
        _ => (None, args),
    };
    let open_store = |root: &str| -> Result<PackageStore, auto_ape::Error> {
        match host_id {
            Some(host) => PackageStore::for_host(root, host),
            None => Ok(PackageStore::new(root)),
        }
    };
    let admit_host = host_id.unwrap_or("autoedit");
    match rest {
        [action, root] if action == "status" => {
            let store = open_store(root)?;
            serde_json::to_string_pretty(&store.catalog()?)
                .map_err(|err| auto_ape::Error::Manifest(err.to_string()))
        }
        [action, root, input] => {
            let store = open_store(root)?;
            let revision = store.catalog()?.revision();
            let command = match action.as_str() {
                "install" => Command::Install(Path::new(input)),
                "update" => Command::Update(Path::new(input)),
                "approve-update" => Command::ApproveUpdate(input),
                "rollback" => Command::Rollback(input),
                "uninstall" => Command::Uninstall(input),
                "authorize" => Command::Authorize(input),
                "revoke" => Command::Revoke(input),
                _ => {
                    return Err(auto_ape::Error::Manifest(
                        "usage: ape [--host HOST] status ROOT | install/update ROOT PACKAGE | rollback/uninstall/authorize/revoke ROOT ID".into(),
                    ))
                }
            };
            Ok(store
                .apply_with(revision, command, |pkg, bytes| {
                    admit_package_for_host(admit_host, pkg, bytes)
                })?
                .revision()
                .to_string())
        }
        _ => Err(auto_ape::Error::Manifest(
            "usage: ape [--host HOST] status ROOT | install/update ROOT PACKAGE | rollback/uninstall/authorize/revoke ROOT ID"
                .into(),
        )),
    }
}

pub(super) struct Outline {
    stamp: Stamp,
    language: String,
    items: Vec<OutlineItem>,
}

enum JobKind {
    Syntax(mpsc::Sender<Option<Highlight>>),
    Outline(mpsc::Sender<Option<Outline>>),
}

struct Job {
    package: Package,
    stamp: Stamp,
    text: String,
    kind: JobKind,
}

pub(super) struct EditorSlot<T> {
    pending: Option<(Stamp, Receiver<Option<T>>)>,
    completed: Option<Stamp>,
    visible: Option<Arc<T>>,
}

impl<T> Default for EditorSlot<T> {
    fn default() -> Self {
        Self {
            pending: None,
            completed: None,
            visible: None,
        }
    }
}

pub(super) type EditorHighlight = EditorSlot<Highlight>;
pub(super) type EditorOutline = EditorSlot<Outline>;

#[derive(Default)]
pub(super) struct EditorDiagnostics {
    generation: u64,
    revision: u64,
    items: Vec<DiagnosticItem>,
}

impl EditorDiagnostics {
    pub(super) fn set(
        &mut self,
        generation: u64,
        revision: u64,
        text: &str,
        items: Vec<DiagnosticItem>,
    ) -> Result<(), auto_ape::Error> {
        validate_diagnostics(text, &items)?;
        self.generation = generation;
        self.revision = revision;
        self.items = items;
        Ok(())
    }

    pub(super) fn clear(&mut self) {
        self.items.clear();
    }

    pub(super) fn to_json(&self) -> String {
        serde_json::to_string(&self.items).unwrap_or_else(|_| "[]".to_string())
    }
}

pub(super) fn registered_commands(
    catalog: &Catalog,
    store: &PackageStore,
) -> Vec<CommandDescriptor> {
    let Ok(entries) = catalog.select_all_for_point(COMMAND_POINT) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (pkg, contrib, _) in entries {
        if contrib.payload != Payload::Resource {
            continue;
        }
        let Ok(bytes) = store.read_contribution_payload(pkg, &contrib) else {
            continue;
        };
        let Ok(cmds) = serde_json::from_slice::<Vec<CommandDescriptor>>(&bytes) else {
            continue;
        };
        if validate_commands(&cmds).is_ok() {
            out.extend(cmds);
        }
    }
    out
}

fn byte_offset_to_cursor(text: &str, offset: usize) -> Cursor {
    let prefix = &text[..offset];
    let line = prefix.bytes().filter(|&b| b == b'\n').count();
    let line_start = prefix.rfind('\n').map(|pos| pos + 1).unwrap_or(0);
    Cursor::new(line, offset - line_start)
}

pub(super) fn apply_action_batch_to_editor(
    core: &CodeEditorCore,
    granted: &BTreeSet<String>,
    batch: &ActionEditBatch,
    font_system: &mut FontSystem,
) -> Result<(), auto_ape::Error> {
    require_capability(granted, CAP_EDITOR_EDIT)?;
    let current_text = core.edit_baseline();
    let current_rev = core.revision();
    validate_action_edits(&current_text, current_rev, batch)?;
    let new_text = auto_ape::apply_action_edits(&current_text, current_rev, batch)?;
    {
        let mut editor = core.editor_lock();
        editor.set_selection(Selection::None);
        editor.start_change();
        for edit in batch.edits.iter().rev() {
            let start_cursor = byte_offset_to_cursor(&current_text, edit.start);
            let end_cursor = byte_offset_to_cursor(&current_text, edit.end);
            if edit.start < edit.end {
                editor.delete_range(start_cursor, end_cursor);
            }
            editor.set_cursor(start_cursor);
            if !edit.new_text.is_empty() {
                editor.insert_string(&edit.new_text, None);
            }
        }
        editor.finish_change();
        editor.with_buffer_mut(|b| b.shape_until_scroll(font_system, false));
    }
    core.bump_after_edit();
    core.push_delta_from_texts(&current_text, &new_text);
    core.ape_diagnostics.lock().unwrap().clear();
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct ThemeProjection {
    pub dark: bool,
    pub surface: String,
    pub foreground: String,
    pub accent: String,
}

impl Default for ThemeProjection {
    fn default() -> Self {
        Self {
            dark: true,
            surface: "#1e1e1e".into(),
            foreground: "#d4d4d4".into(),
            accent: "#569cd6".into(),
        }
    }
}

#[derive(Default)]
pub(super) struct ApeUiMountRegistry {
    pub theme: ThemeProjection,
    pub panels: Vec<auto_ape::PanelDescriptor>,
    pub status_items: Vec<auto_ape::StatusItemDescriptor>,
    pub settings_forms: BTreeMap<String, Vec<auto_ape::SettingsFormField>>,
}

impl ApeUiMountRegistry {
    pub(super) fn set_theme(&mut self, theme: ThemeProjection) {
        self.theme = theme;
    }

    pub(super) fn mount_from_catalog(
        &mut self,
        catalog: &Catalog,
        store: &PackageStore,
    ) -> Result<(), auto_ape::Error> {
        let mut next_panels = Vec::new();
        for (pkg, contrib, _) in catalog.select_all_for_point(auto_ape::UI_PANEL_POINT)? {
            let granted = catalog.granted_permissions(pkg.id());
            if contrib.payload == Payload::Resource {
                let bytes = store.read_contribution_payload(pkg, &contrib)?;
                let panel: auto_ape::PanelDescriptor = serde_json::from_slice(&bytes)
                    .map_err(|err| auto_ape::Error::Resource(err.to_string()))?;
                auto_ape::validate_panel_descriptor(&panel, granted)?;
                next_panels.push(panel);
            }
        }
        let mut next_status = Vec::new();
        for (pkg, contrib, _) in catalog.select_all_for_point(auto_ape::UI_STATUS_POINT)? {
            let granted = catalog.granted_permissions(pkg.id());
            if contrib.payload == Payload::Resource {
                let bytes = store.read_contribution_payload(pkg, &contrib)?;
                let item: auto_ape::StatusItemDescriptor = serde_json::from_slice(&bytes)
                    .map_err(|err| auto_ape::Error::Resource(err.to_string()))?;
                auto_ape::validate_status_item(&item, granted)?;
                next_status.push(item);
            }
        }
        next_status.sort_by(|a, b| b.priority.unwrap_or(0).cmp(&a.priority.unwrap_or(0)));

        let mut next_forms = BTreeMap::new();
        for (pkg, _, _) in catalog.select_all_for_point(auto_ape::UI_SETTINGS_POINT)? {
            let storage = store.plugin_storage(pkg.id(), catalog).ok();
            let form = auto_ape::derive_settings_form(pkg.settings(), storage.as_ref())?;
            next_forms.insert(pkg.id().to_string(), form);
        }

        self.panels = next_panels;
        self.status_items = next_status;
        self.settings_forms = next_forms;
        Ok(())
    }

    pub(super) fn snapshot_json(&self) -> String {
        serde_json::json!({
            "theme": self.theme,
            "panels": self.panels,
            "status_items": self.status_items,
            "settings_forms": self.settings_forms,
        })
        .to_string()
    }
}

pub(super) fn apply_intelligence_response(
    core: &CodeEditorCore,
    granted: &BTreeSet<String>,
    resp: &auto_ape::IntelligenceResponse,
    font_system: &mut FontSystem,
) -> Result<Vec<auto_ape::CompletionItem>, auto_ape::Error> {
    let text = core.edit_baseline();
    let rev = core.revision();
    auto_ape::validate_intelligence_response(&text, rev, resp)?;
    if !resp.edits.is_empty() {
        core.apply_ape_action(
            granted,
            &ActionEditBatch {
                base_revision: resp.base_revision,
                edits: resp.edits.clone(),
            },
            font_system,
        )?;
    }
    Ok(resp.completions.clone())
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct MarketplaceInstalledItem {
    pub id: String,
    pub version: String,
    pub generation: u64,
    pub authorized: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct MarketplacePendingApproval {
    pub id: String,
    pub active_version: String,
    pub pending_version: String,
    pub new_permissions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct MarketplaceMonitorItem {
    pub plugin_id: String,
    pub generation: u64,
    pub slice_count: u64,
    pub total_fuel: u64,
    pub last_fault: Option<String>,
}

#[derive(Default)]
pub(super) struct MarketplaceHostView {
    pub installed: Vec<MarketplaceInstalledItem>,
    pub discoverable: Vec<auto_ape::RemoteEntry>,
    pub pending_approvals: Vec<MarketplacePendingApproval>,
    pub monitors: Vec<MarketplaceMonitorItem>,
}

impl MarketplaceHostView {
    pub(super) fn refresh(
        &mut self,
        catalog: &Catalog,
        discoverable: Vec<auto_ape::RemoteEntry>,
        monitors: Vec<MarketplaceMonitorItem>,
    ) {
        let mut installed = Vec::new();
        let mut pending_approvals = Vec::new();
        for summary in catalog.summaries() {
            installed.push(MarketplaceInstalledItem {
                id: summary.id.clone(),
                version: summary.active_version.clone(),
                generation: summary.generation,
                authorized: summary.authorized,
            });
            if let Some(pending_version) = summary.pending_version {
                pending_approvals.push(MarketplacePendingApproval {
                    id: summary.id,
                    active_version: summary.active_version,
                    pending_version,
                    new_permissions: summary.pending_new_permissions,
                });
            }
        }
        self.installed = installed;
        self.discoverable = discoverable;
        self.pending_approvals = pending_approvals;
        self.monitors = monitors;
    }

    pub(super) fn approve_pending(
        store: &PackageStore,
        catalog: &Catalog,
        plugin_id: &str,
    ) -> Result<Catalog, auto_ape::Error> {
        store.apply_with(
            catalog.revision(),
            Command::ApproveUpdate(plugin_id),
            admit_package,
        )
    }

    pub(super) fn disable_or_uninstall(
        store: &PackageStore,
        catalog: &Catalog,
        plugin_id: &str,
    ) -> Result<Catalog, auto_ape::Error> {
        store.apply_with(catalog.revision(), Command::Revoke(plugin_id), admit_package)
    }

    pub(super) fn snapshot_json(&self) -> String {
        serde_json::json!({
            "installed": self.installed,
            "discoverable": self.discoverable,
            "pending_approvals": self.pending_approvals,
            "monitors": self.monitors,
        })
        .to_string()
    }
}

impl<T> EditorSlot<T> {
    fn discard_retired(&mut self, catalog: &Catalog) {
        if self
            .pending
            .as_ref()
            .is_some_and(|(stamp, _)| !catalog.is_active(stamp.generation))
        {
            self.pending = None;
        }
        if self
            .completed
            .as_ref()
            .is_some_and(|stamp| !catalog.is_active(stamp.generation))
        {
            self.completed = None;
            self.visible = None;
        }
    }

    fn receive(&mut self, stamp: &Stamp) {
        if let Some((pending, reply)) = self.pending.take() {
            match reply.try_recv() {
                Ok(result) if &pending == stamp => {
                    self.completed = Some(pending);
                    self.visible = result.map(Arc::new);
                }
                Ok(_) | Err(mpsc::TryRecvError::Disconnected) => {}
                Err(mpsc::TryRecvError::Empty) => self.pending = Some((pending, reply)),
            }
        }
    }
}

#[derive(Default, serde::Serialize)]
struct Stats {
    payload_reads: u64,
    activations: u64,
    live_providers: usize,
    dropped_providers: u64,
    cancelled_runs: u64,
    budget_rejections: u64,
    source_compiles: u64,
    code_calls: u64,
    last_error: Option<String>,
    per_language_reads: BTreeMap<String, u64>,
    per_language_activations: BTreeMap<String, u64>,
    per_language_compile_us: BTreeMap<String, u64>,
    per_language_highlight_calls: BTreeMap<String, u64>,
    per_language_last_highlight_us: BTreeMap<String, u64>,
}

struct Host {
    host_id: Option<String>,
    root: std::path::PathBuf,
    store: PackageStore,
    catalog: Arc<Mutex<Catalog>>,
    jobs: SyncSender<Job>,
    stats: Arc<Mutex<Stats>>,
    tabs: Arc<Mutex<auto_ape::EditorTabManager>>,
    tasks: Arc<Mutex<auto_ape::TaskManager>>,
    lsp_sessions: Arc<Mutex<auto_ape::LspSessionManager>>,
    doc_events: Arc<Mutex<auto_ape::DocumentEventDispatcher>>,
}

fn extract_ui_text_preview(node: &auto_ape::UiNode) -> String {
    match node {
        auto_ape::UiNode::Text { value } => value.clone(),
        auto_ape::UiNode::Column { children } | auto_ape::UiNode::Row { children } => children
            .iter()
            .map(extract_ui_text_preview)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        auto_ape::UiNode::Button { label, .. } | auto_ape::UiNode::Badge { label } => label.clone(),
        auto_ape::UiNode::Table { id, total_rows, .. } => {
            format!("[table:{id} {total_rows}r]")
        }
        _ => String::new(),
    }
}

pub(super) fn build_ape_state_json(
    store: &PackageStore,
    root: &Path,
    catalog: &Catalog,
    last_error: Option<&str>,
) -> String {
    let mut market = MarketplaceHostView::default();
    market.refresh(catalog, Vec::new(), Vec::new());

    let mut mounts = ApeUiMountRegistry::default();
    let mount_err = mounts.mount_from_catalog(catalog, store).err().map(|e| e.to_string());

    let panels: Vec<serde_json::Value> = mounts
        .panels
        .iter()
        .map(|p| {
            serde_json::json!({
                "id": p.id,
                "title": p.title,
                "location": format!("{:?}", p.location).to_lowercase(),
                "text_preview": extract_ui_text_preview(&p.view),
            })
        })
        .collect();

    let dev_sandbox_path = root.join("dev-sandbox").join("state.json");
    let dev_sandbox: Option<serde_json::Value> = std::fs::read(&dev_sandbox_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());

    let summary = format!("{} plugins ({} panels)", market.installed.len(), panels.len());
    let panel_title = mounts
        .panels
        .first()
        .map(|p| p.title.clone())
        .unwrap_or_default();
    let panel_text = mounts
        .panels
        .first()
        .map(|p| extract_ui_text_preview(&p.view))
        .unwrap_or_default();
    let pending_id = market
        .pending_approvals
        .first()
        .map(|p| p.id.clone())
        .unwrap_or_default();
    let pending_perms = market
        .pending_approvals
        .first()
        .map(|p| p.new_permissions.join(", "))
        .unwrap_or_default();
    let dev_badge = dev_sandbox
        .as_ref()
        .and_then(|v| v.get("badge").and_then(|b| b.as_str()))
        .unwrap_or("")
        .to_string();
    let dev_gen = dev_sandbox
        .as_ref()
        .and_then(|v| v.get("generation").and_then(|g| g.as_u64()))
        .unwrap_or(0);
    let dev_diag = dev_sandbox
        .as_ref()
        .and_then(|v| v.get("last_diagnostic").and_then(|d| d.as_str()))
        .unwrap_or("")
        .to_string();

    let editor_tabs: Vec<serde_json::Value> = catalog
        .select_all_for_point(auto_ape::UI_EDITOR_TAB_POINT)
        .unwrap_or_default()
        .into_iter()
        .map(|(pkg, contrib, gen)| {
            serde_json::json!({
                "plugin_id": pkg.id(),
                "contrib_id": contrib.id,
                "generation": gen,
                "payload": contrib.payload,
            })
        })
        .collect();
    let tasks: Vec<serde_json::Value> = catalog
        .select_all_for_point(auto_ape::PROCESS_TASK_POINT)
        .unwrap_or_default()
        .into_iter()
        .map(|(pkg, contrib, gen)| {
            serde_json::json!({
                "plugin_id": pkg.id(),
                "contrib_id": contrib.id,
                "generation": gen,
            })
        })
        .collect();

    serde_json::json!({
        "ok": true,
        "summary": summary,
        "panel_title": panel_title,
        "panel_text": panel_text,
        "pending_id": pending_id,
        "pending_perms": pending_perms,
        "dev_badge": dev_badge,
        "dev_gen": dev_gen,
        "dev_diag": dev_diag,
        "installed": market.installed,
        "pending_approvals": market.pending_approvals,
        "panels": panels,
        "editor_tabs": editor_tabs,
        "tasks": tasks,
        "status_items": mounts.status_items,
        "dev_sandbox": dev_sandbox,
        "last_error": last_error.map(|s| s.to_string()).or(mount_err),
    })
    .to_string()
}

pub(super) fn ape_state_json() -> String {
    let Some(h) = host() else {
        return "{}".to_string();
    };
    let catalog = h.store.catalog().unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
    let last_err = h.stats.lock().unwrap().last_error.clone();
    build_ape_state_json(&h.store, &h.root, &catalog, last_err.as_deref())
}

pub(super) fn ape_action_json(action_json: &str) -> String {
    let Some(h) = host() else {
        return "{\"ok\":false,\"error\":\"ape host disabled\"}".to_string();
    };
    let parsed: serde_json::Value = match serde_json::from_str(action_json) {
        Ok(v) => v,
        Err(err) => {
            return serde_json::json!({"ok": false, "error": err.to_string()}).to_string()
        }
    };
    let op = parsed.get("op").and_then(|v| v.as_str()).unwrap_or("");
    let res: Result<Catalog, auto_ape::Error> = (|| match op {
        "refresh" => h.store.catalog(),
        "sideload" => {
            let path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let rev = h.store.catalog()?.revision();
            auto_ape::sideload_apepkg(&h.store, rev, Path::new(path), |_, _| Ok(()))
        }
        "approve" => {
            let id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let cur = h.store.catalog()?;
            MarketplaceHostView::approve_pending(&h.store, &cur, id)
        }
        "revoke" => {
            let id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let rev = h.store.catalog()?.revision();
            h.store.apply(rev, auto_ape::Command::Revoke(id))
        }
        "authorize" => {
            let id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let rev = h.store.catalog()?.revision();
            h.store.apply(rev, auto_ape::Command::Authorize(id))
        }
        "uninstall" => {
            let id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let cur = h.store.catalog()?;
            MarketplaceHostView::disable_or_uninstall(&h.store, &cur, id)
        }
        other => Err(auto_ape::Error::Manifest(format!("unknown ape action: {other}"))),
    })();
    match res {
        Ok(new_cat) => {
            *h.catalog.lock().unwrap() = new_cat.clone();
            h.stats.lock().unwrap().last_error = None;
            build_ape_state_json(&h.store, &h.root, &new_cat, None)
        }
        Err(err) => {
            let msg = err.to_string();
            h.stats.lock().unwrap().last_error = Some(msg.clone());
            serde_json::json!({"ok": false, "error": msg}).to_string()
        }
    }
}

fn path_suffix_lower(path: &str) -> Option<String> {
    let ext = Path::new(path).extension()?.to_str()?;
    Some(format!(".{}", ext.to_ascii_lowercase()))
}

fn diff_err_envelope(msg: &str) -> String {
    serde_json::json!({
        "hunks": [],
        "rows": [],
        "adds": 0,
        "dels": 0,
        "important_adds": 0,
        "important_dels": 0,
        "unimportant_hunks": 0,
        "truncated": false,
        "degraded": false,
        "err": msg,
        "active_provider": "",
        "active_filter": "",
        "ape_notice": serde_json::Value::Null,
    })
    .to_string()
}

fn attach_ape_diff_meta(
    envelope_json: &str,
    active_provider: &str,
    active_filter: &str,
    notice: Option<&auto_ape::DiffFallbackNotice>,
) -> String {
    let mut body = envelope_json.trim_end_matches('}').to_string();
    let p = serde_json::to_string(active_provider).unwrap_or_else(|_| "\"\"".into());
    let f = serde_json::to_string(active_filter).unwrap_or_else(|_| "\"\"".into());
    let n = match notice {
        Some(n) => serde_json::to_string(n).unwrap_or_else(|_| "null".into()),
        None => "null".into(),
    };
    body.push_str(&format!(
        ",\"active_provider\":{p},\"active_filter\":{f},\"ape_notice\":{n}}}"
    ));
    body
}

pub(super) fn build_ape_diff_catalog_json(catalog: &Catalog) -> String {
    let to_entry = |pkg: &Package, contrib: &auto_ape::Contribution| {
        serde_json::json!({
            "id": pkg.id(),
            "contrib_id": contrib.id,
            "title": contrib.id,
            "point": contrib.point,
            "language": contrib.language.clone().unwrap_or_default(),
            "suffixes": contrib.suffixes,
            "payload": contrib.payload,
        })
    };
    let providers: Vec<serde_json::Value> = catalog
        .select_all_for_point(auto_ape::DIFF_PROVIDER_POINT)
        .unwrap_or_default()
        .into_iter()
        .map(|(pkg, contrib, _)| to_entry(pkg, &contrib))
        .collect();
    let filters: Vec<serde_json::Value> = catalog
        .select_all_for_point(auto_ape::DIFF_FILTER_POINT)
        .unwrap_or_default()
        .into_iter()
        .map(|(pkg, contrib, _)| to_entry(pkg, &contrib))
        .collect();
    serde_json::json!({
        "providers": providers,
        "filters": filters,
        "err": "",
    })
    .to_string()
}

pub(super) fn ape_diff_catalog_json() -> String {
    let Some(h) = host() else {
        return "{\"providers\":[],\"filters\":[],\"err\":\"\"}".to_string();
    };
    let catalog = h
        .store
        .catalog()
        .unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
    build_ape_diff_catalog_json(&catalog)
}

fn resolve_diff_contribution<'a>(
    catalog: &'a Catalog,
    point: &str,
    selector: &str,
    path_a: &str,
    path_b: &str,
) -> Result<Option<(&'a Package, auto_ape::Contribution)>, auto_ape::DiffFallbackNotice> {
    let entries = catalog.select_all_for_point(point).unwrap_or_default();
    if selector == "auto" {
        let suf_a = path_suffix_lower(path_a);
        let suf_b = path_suffix_lower(path_b);
        let mut matched: Vec<(&Package, auto_ape::Contribution)> = entries
            .into_iter()
            .filter(|(_, c, _)| {
                suf_a.as_deref().is_some_and(|s| c.matches_suffix(s))
                    || suf_b.as_deref().is_some_and(|s| c.matches_suffix(s))
            })
            .map(|(p, c, _)| (p, c))
            .collect();
        if matched.len() > 1 {
            let code = if point == auto_ape::DIFF_PROVIDER_POINT {
                "provider_conflict"
            } else {
                "filter_conflict"
            };
            return Err(auto_ape::DiffFallbackNotice::new(
                code,
                format!("multiple active contributions matched for {point}"),
                None,
            ));
        }
        return Ok(matched.pop());
    }
    for (pkg, contrib, _) in entries {
        if pkg.id() == selector || format!("{}:{}", pkg.id(), contrib.id) == selector {
            return Ok(Some((pkg, contrib)));
        }
    }
    let code = if point == auto_ape::DIFF_PROVIDER_POINT {
        "provider_not_found"
    } else {
        "filter_not_found"
    };
    Err(auto_ape::DiffFallbackNotice::new(
        code,
        format!("requested {point} `{selector}` is not active or unauthorized"),
        Some(selector),
    ))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_ape_diff_with_store(
    store: &PackageStore,
    catalog: &Catalog,
    path_a: &str,
    path_b: &str,
    ctx: usize,
    provider_id: &str,
    filter_id: &str,
    hide_unimportant: bool,
    cancel: &AtomicBool,
) -> String {
    use auto_text_core::diff::envelope::{
        diff_files_envelope_ext, diff_lines_envelope_ext, DiffExtOptions,
    };
    use auto_text_core::diff::{FilterRuleSet, FilterRuleSpec, MAX_FILTER_FILE_BYTES};

    let ctx = if ctx == 0 { 3 } else { ctx };
    if !Path::new(path_a).is_file() {
        return diff_err_envelope(&format!("文件不存在: {path_a}"));
    }
    if !Path::new(path_b).is_file() {
        return diff_err_envelope(&format!("文件不存在: {path_b}"));
    }
    let (raw_a, raw_b) = match (
        std::fs::read_to_string(path_a),
        std::fs::read_to_string(path_b),
    ) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return diff_err_envelope(&format!("读取失败: {e}")),
    };

    let mut notice: Option<auto_ape::DiffFallbackNotice> = None;
    let mut active_provider = String::new();
    let mut active_filter = String::new();

    struct CanonicalState {
        lines_a: Vec<String>,
        lines_b: Vec<String>,
        orig_a: Vec<usize>,
        orig_b: Vec<usize>,
        unimp_a: Vec<usize>,
        unimp_b: Vec<usize>,
    }
    let mut canonical: Option<CanonicalState> = None;

    let prov_sel = if provider_id.is_empty() {
        "auto"
    } else {
        provider_id
    };
    if prov_sel != "native" {
        match resolve_diff_contribution(
            catalog,
            auto_ape::DIFF_PROVIDER_POINT,
            prov_sel,
            path_a,
            path_b,
        ) {
            Ok(Some((pkg, contrib))) => {
                #[cfg(feature = "ape-av")]
                {
                    match store
                        .read_contribution_payload(pkg, &contrib)
                        .and_then(|bytes| {
                            auto_ape::DiffProviderRunner::prepare(contrib.payload, &bytes)
                        }) {
                        Ok(runner) => {
                            let input = auto_ape::DiffProviderInput {
                                path_a: path_a.to_string(),
                                path_b: path_b.to_string(),
                                text_a: raw_a.clone(),
                                text_b: raw_b.clone(),
                                settings: serde_json::json!({}),
                            };
                            match runner.run_with_cancel(
                                pkg.id(),
                                &input,
                                &auto_ape::DiffProviderConfig::default(),
                                cancel,
                            ) {
                                auto_ape::DiffProviderRunOutcome::Ok(
                                    auto_ape::DiffProviderOutput::CanonicalLines {
                                        lines_a,
                                        lines_b,
                                        orig_line_a,
                                        orig_line_b,
                                        unimportant_lines_a,
                                        unimportant_lines_b,
                                        ..
                                    },
                                ) => {
                                    active_provider = pkg.id().to_string();
                                    canonical = Some(CanonicalState {
                                        lines_a,
                                        lines_b,
                                        orig_a: orig_line_a,
                                        orig_b: orig_line_b,
                                        unimp_a: unimportant_lines_a,
                                        unimp_b: unimportant_lines_b,
                                    });
                                }
                                auto_ape::DiffProviderRunOutcome::Ok(_) => {
                                    notice = Some(auto_ape::DiffFallbackNotice::new(
                                        "unsupported_mode",
                                        "structured_table mode is reserved for Wave VI-A2",
                                        Some(pkg.id()),
                                    ));
                                }
                                auto_ape::DiffProviderRunOutcome::Fallback(n) => {
                                    notice = Some(n);
                                }
                            }
                        }
                        Err(err) => {
                            notice = Some(auto_ape::DiffFallbackNotice::new(
                                "av_trap",
                                err.to_string(),
                                Some(pkg.id()),
                            ));
                        }
                    }
                }
                #[cfg(not(feature = "ape-av"))]
                {
                    let _ = (store, &contrib, cancel);
                    notice = Some(auto_ape::DiffFallbackNotice::new(
                        "av_unavailable",
                        "host built without ape-av feature",
                        Some(pkg.id()),
                    ));
                }
            }
            Ok(None) => {}
            Err(n) => notice = Some(n),
        }
    }

    let mut compiled_filter: Option<FilterRuleSet> = None;
    let mut filter_unimp_a: Vec<usize> = Vec::new();
    let mut filter_unimp_b: Vec<usize> = Vec::new();
    if !filter_id.is_empty() {
        match resolve_diff_contribution(
            catalog,
            auto_ape::DIFF_FILTER_POINT,
            filter_id,
            path_a,
            path_b,
        ) {
            Ok(Some((pkg, contrib))) => {
                if raw_a.len().max(raw_b.len()) > MAX_FILTER_FILE_BYTES {
                    if notice.is_none() {
                        notice = Some(auto_ape::DiffFallbackNotice::new(
                            "filter_skipped",
                            "file exceeds 50 MiB filter budget; skipping diff filter",
                            Some(pkg.id()),
                        ));
                    }
                } else {
                    match contrib.payload {
                        Payload::Resource => {
                            match store
                                .read_contribution_payload(pkg, &contrib)
                                .and_then(|bytes| auto_ape::parse_diff_filter_resource(&bytes))
                            {
                                Ok(doc) => {
                                    let specs: Vec<FilterRuleSpec> = doc
                                        .rules
                                        .into_iter()
                                        .map(|r| match r {
                                            auto_ape::DiffFilterRule::IgnoreLeadingTrailingWs { id } => {
                                                FilterRuleSpec::IgnoreLeadingTrailingWs { id }
                                            }
                                            auto_ape::DiffFilterRule::IgnoreAllWs { id } => {
                                                FilterRuleSpec::IgnoreAllWs { id }
                                            }
                                            auto_ape::DiffFilterRule::LineCommentPrefixes { id, prefixes } => {
                                                FilterRuleSpec::LineCommentPrefixes { id, prefixes }
                                            }
                                            auto_ape::DiffFilterRule::UnimportantRegex { id, pattern } => {
                                                FilterRuleSpec::UnimportantRegex { id, pattern }
                                            }
                                        })
                                        .collect();
                                    match FilterRuleSet::compile(&specs) {
                                        Ok(set) => {
                                            active_filter = pkg.id().to_string();
                                            compiled_filter = Some(set);
                                        }
                                        Err(err) => {
                                            if notice.is_none() {
                                                notice = Some(auto_ape::DiffFallbackNotice::new(
                                                    "filter_skipped",
                                                    err.to_string(),
                                                    Some(pkg.id()),
                                                ));
                                            }
                                        }
                                    }
                                }
                                Err(err) => {
                                    if notice.is_none() {
                                        notice = Some(auto_ape::DiffFallbackNotice::new(
                                            "filter_skipped",
                                            err.to_string(),
                                            Some(pkg.id()),
                                        ));
                                    }
                                }
                            }
                        }
                        Payload::Abc | Payload::Source => {
                            #[cfg(feature = "ape-av")]
                            {
                                let (la, lb) = match &canonical {
                                    Some(c) => (c.lines_a.len(), c.lines_b.len()),
                                    None => (raw_a.lines().count(), raw_b.lines().count()),
                                };
                                let input = auto_ape::DiffProviderInput {
                                    path_a: path_a.to_string(),
                                    path_b: path_b.to_string(),
                                    text_a: raw_a.clone(),
                                    text_b: raw_b.clone(),
                                    settings: serde_json::json!({}),
                                };
                                match store
                                    .read_contribution_payload(pkg, &contrib)
                                    .and_then(|bytes| {
                                        auto_ape::DiffFilterCodeRunner::prepare(
                                            contrib.payload,
                                            &bytes,
                                        )
                                    })
                                    .and_then(|runner| {
                                        runner.run_with_cancel(&input, la, lb, cancel)
                                    }) {
                                    Ok(out) => {
                                        active_filter = pkg.id().to_string();
                                        filter_unimp_a = out.unimportant_lines_a;
                                        filter_unimp_b = out.unimportant_lines_b;
                                    }
                                    Err(err) => {
                                        if notice.is_none() {
                                            notice = Some(auto_ape::DiffFallbackNotice::new(
                                                "filter_skipped",
                                                err.to_string(),
                                                Some(pkg.id()),
                                            ));
                                        }
                                    }
                                }
                            }
                            #[cfg(not(feature = "ape-av"))]
                            if notice.is_none() {
                                notice = Some(auto_ape::DiffFallbackNotice::new(
                                    "av_unavailable",
                                    "host built without ape-av feature",
                                    Some(pkg.id()),
                                ));
                            }
                        }
                        Payload::TreesitterQuery => {}
                    }
                }
            }
            Ok(None) => {}
            Err(n) => {
                if notice.is_none() {
                    notice = Some(n);
                }
            }
        }
    }

    let envelope = match canonical {
        Some(mut c) => {
            c.unimp_a.extend(filter_unimp_a);
            c.unimp_b.extend(filter_unimp_b);
            let a_refs: Vec<&str> = c.lines_a.iter().map(String::as_str).collect();
            let b_refs: Vec<&str> = c.lines_b.iter().map(String::as_str).collect();
            diff_lines_envelope_ext(
                &a_refs,
                &b_refs,
                &DiffExtOptions {
                    ctx,
                    filter: compiled_filter.as_ref(),
                    orig_line_a: Some(&c.orig_a),
                    orig_line_b: Some(&c.orig_b),
                    unimportant_lines_a: Some(&c.unimp_a),
                    unimportant_lines_b: Some(&c.unimp_b),
                    hide_unimportant,
                },
            )
        }
        None => diff_files_envelope_ext(
            &raw_a,
            &raw_b,
            &DiffExtOptions {
                ctx,
                filter: compiled_filter.as_ref(),
                unimportant_lines_a: if filter_unimp_a.is_empty() {
                    None
                } else {
                    Some(&filter_unimp_a)
                },
                unimportant_lines_b: if filter_unimp_b.is_empty() {
                    None
                } else {
                    Some(&filter_unimp_b)
                },
                hide_unimportant,
                ..Default::default()
            },
        ),
    };
    attach_ape_diff_meta(&envelope, &active_provider, &active_filter, notice.as_ref())
}

pub(super) fn ape_diff_json(
    path_a: &str,
    path_b: &str,
    ctx: usize,
    provider_id: &str,
    filter_id: &str,
    hide_unimportant: bool,
) -> String {
    if let Some(h) = host() {
        let catalog = h
            .store
            .catalog()
            .unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
        let cancel = AtomicBool::new(false);
        return run_ape_diff_with_store(
            &h.store,
            &catalog,
            path_a,
            path_b,
            ctx,
            provider_id,
            filter_id,
            hide_unimportant,
            &cancel,
        );
    }
    let ctx = if ctx == 0 { 3 } else { ctx };
    if !Path::new(path_a).is_file() {
        return diff_err_envelope(&format!("文件不存在: {path_a}"));
    }
    if !Path::new(path_b).is_file() {
        return diff_err_envelope(&format!("文件不存在: {path_b}"));
    }
    match (
        std::fs::read_to_string(path_a),
        std::fs::read_to_string(path_b),
    ) {
        (Ok(a), Ok(b)) => {
            let env = auto_text_core::diff::envelope::diff_files_envelope_ext(
                &a,
                &b,
                &auto_text_core::diff::envelope::DiffExtOptions {
                    ctx,
                    hide_unimportant,
                    ..Default::default()
                },
            );
            attach_ape_diff_meta(&env, "", "", None)
        }
        (Err(e), _) | (_, Err(e)) => diff_err_envelope(&format!("读取失败: {e}")),
    }
}

fn tab_err_json(tab_id: &str, status: auto_ape::TabInstanceStatus, err: &str) -> String {
    serde_json::json!({
        "ok": false,
        "tab_id": tab_id,
        "plugin_id": "",
        "tab_type": "",
        "title": "",
        "status": status,
        "request_gen": 0,
        "view": serde_json::Value::Null,
        "host_action": serde_json::Value::Null,
        "err": err,
    })
    .to_string()
}

fn tab_snapshot_json(snap: &auto_ape::EditorTabViewSnapshot) -> String {
    serde_json::to_string(snap)
        .unwrap_or_else(|e| tab_err_json(&snap.tab_id, snap.status, &e.to_string()))
}

fn load_plugin_settings_json(
    store: &PackageStore,
    catalog: &Catalog,
    pkg: &Package,
) -> serde_json::Value {
    let storage = store.plugin_storage(pkg.id(), catalog).ok();
    match auto_ape::derive_settings_form(pkg.settings(), storage.as_ref()) {
        Ok(fields) => {
            let mut map = serde_json::Map::new();
            for field in fields {
                map.insert(field.key, field.value);
            }
            serde_json::Value::Object(map)
        }
        Err(_) => serde_json::json!({}),
    }
}

fn resolve_editor_tab_contribution<'a>(
    catalog: &'a Catalog,
    store: &PackageStore,
    plugin_id: &str,
    tab_type: &str,
) -> Result<(&'a Package, auto_ape::Contribution, u64, auto_ape::TabDescriptor), auto_ape::Error> {
    let entries = catalog.select_all_for_point(auto_ape::UI_EDITOR_TAB_POINT)?;
    for (pkg, contrib, gen) in entries {
        if pkg.id() != plugin_id {
            continue;
        }
        let Some(granted) = catalog.granted_permissions(pkg.id()) else {
            return Err(auto_ape::Error::Permission(
                "editor tab requires ui.render".into(),
            ));
        };
        auto_ape::require_capability(granted, auto_ape::CAP_UI_RENDER)?;
        match contrib.payload {
            Payload::Resource => {
                let bytes = store.read_contribution_payload(pkg, &contrib)?;
                let desc: auto_ape::TabDescriptor = serde_json::from_slice(&bytes)
                    .map_err(|err| auto_ape::Error::Resource(err.to_string()))?;
                auto_ape::validate_tab_descriptor(&desc, Some(granted))?;
                if tab_type.is_empty() || desc.tab_type == tab_type || contrib.id == tab_type {
                    return Ok((pkg, contrib, gen, desc));
                }
            }
            Payload::Source | Payload::Abc => {
                if tab_type.is_empty() || contrib.id == tab_type {
                    let desc = auto_ape::TabDescriptor {
                        tab_type: if tab_type.is_empty() {
                            contrib.id.clone()
                        } else {
                            tab_type.to_string()
                        },
                        title: contrib.id.clone(),
                        icon: None,
                        activation: vec![],
                        supports_multiple_instances: true,
                        view: None,
                    };
                    auto_ape::validate_tab_descriptor(&desc, Some(granted))?;
                    return Ok((pkg, contrib, gen, desc));
                }
            }
            Payload::TreesitterQuery => {}
        }
    }
    Err(auto_ape::Error::Resource(format!(
        "authorized ui.editor_tab/v1 `{plugin_id}:{tab_type}` not found"
    )))
}

pub(super) fn run_ape_tab_open_with_store(
    store: &PackageStore,
    catalog: &Catalog,
    tabs: &Mutex<auto_ape::EditorTabManager>,
    plugin_id: &str,
    tab_type: &str,
    init_json: &str,
) -> String {
    let init_val: serde_json::Value = if init_json.trim().is_empty() {
        serde_json::json!({})
    } else {
        match serde_json::from_str(init_json) {
            Ok(v) => v,
            Err(err) => {
                return tab_err_json("", auto_ape::TabInstanceStatus::Closed, &err.to_string())
            }
        }
    };

    let (pkg, contrib, gen, desc) =
        match resolve_editor_tab_contribution(catalog, store, plugin_id, tab_type) {
            Ok(found) => found,
            Err(err) => {
                return tab_err_json("", auto_ape::TabInstanceStatus::Closed, &err.to_string())
            }
        };
    let Some(granted) = catalog.granted_permissions(pkg.id()) else {
        return tab_err_json(
            "",
            auto_ape::TabInstanceStatus::Closed,
            "missing granted permissions",
        );
    };
    {
        let mgr = tabs.lock().unwrap();
        if let Err(err) = mgr.can_open(pkg.id(), &desc, granted) {
            return tab_err_json("", auto_ape::TabInstanceStatus::Closed, &err.to_string());
        }
    }

    let initial_reply = match contrib.payload {
        Payload::Resource => None,
        Payload::Source | Payload::Abc => {
            #[cfg(feature = "ape-av")]
            {
                let settings = load_plugin_settings_json(store, catalog, pkg);
                let req = auto_ape::EditorTabRequest {
                    op: "open".into(),
                    tab_id: String::new(),
                    tab_type: desc.tab_type.clone(),
                    request_gen: 1,
                    init: init_val.clone(),
                    state: serde_json::json!({}),
                    action: None,
                    payload: None,
                    settings,
                };
                let cancel = AtomicBool::new(false);
                Some(
                    store
                        .read_contribution_payload(pkg, &contrib)
                        .and_then(|bytes| {
                            auto_ape::EditorTabCodeRunner::prepare(contrib.payload, &bytes)
                        })
                        .and_then(|runner| {
                            runner.run_with_cancel(
                                &req,
                                &auto_ape::EditorTabExecConfig::default(),
                                &cancel,
                            )
                        }),
                )
            }
            #[cfg(not(feature = "ape-av"))]
            {
                let _ = (store, pkg);
                Some(Err(auto_ape::Error::Compatibility(
                    "AV provider not enabled".into(),
                )))
            }
        }
        Payload::TreesitterQuery => {
            Some(Err(auto_ape::Error::Compatibility(
                "treesitter_query not supported".into(),
            )))
        }
    };

    let mut mgr = tabs.lock().unwrap();
    match mgr.open_tab(
        pkg.id(),
        &contrib.id,
        gen,
        &desc,
        granted,
        init_val,
        initial_reply,
    ) {
        Ok(snap) => tab_snapshot_json(&snap),
        Err(err) => tab_err_json("", auto_ape::TabInstanceStatus::Closed, &err.to_string()),
    }
}

pub(super) fn run_ape_tab_event_with_store(
    store: &PackageStore,
    catalog: &Catalog,
    tabs: &Mutex<auto_ape::EditorTabManager>,
    tab_id: &str,
    action: &str,
    payload_json: &str,
) -> String {
    let payload_val: serde_json::Value = if payload_json.trim().is_empty() {
        serde_json::json!({})
    } else {
        match serde_json::from_str(payload_json) {
            Ok(v) => v,
            Err(err) => {
                return tab_err_json(tab_id, auto_ape::TabInstanceStatus::Faulted, &err.to_string())
            }
        }
    };

    let (req_gen, cancel, req, plugin_id, contrib_id, pkg_gen) = {
        let mut mgr = tabs.lock().unwrap();
        let settings = match mgr.get_view(tab_id).and_then(|s| {
            catalog
                .select_all_for_point(auto_ape::UI_EDITOR_TAB_POINT)
                .ok()
                .and_then(|entries| {
                    entries
                        .into_iter()
                        .find(|(p, _, _)| p.id() == s.plugin_id)
                        .map(|(p, _, _)| p)
                })
        }) {
            Some(pkg) => load_plugin_settings_json(store, catalog, pkg),
            None => serde_json::json!({}),
        };
        match mgr.begin_event(tab_id, action, &payload_val, settings) {
            Ok(tuple) => tuple,
            Err(err) => {
                return tab_err_json(tab_id, auto_ape::TabInstanceStatus::Closed, &err.to_string())
            }
        }
    };

    if !catalog.is_active(pkg_gen) {
        let mut mgr = tabs.lock().unwrap();
        let _ = mgr.commit_async_result(
            tab_id,
            req_gen,
            Err(auto_ape::Error::Permission(
                "plugin generation retired or revoked".into(),
            )),
        );
        return match mgr.get_view(tab_id) {
            Some(snap) => tab_snapshot_json(&snap),
            None => tab_err_json(tab_id, auto_ape::TabInstanceStatus::Closed, "tab not found"),
        };
    }

    let entry = catalog
        .select_all_for_point(auto_ape::UI_EDITOR_TAB_POINT)
        .unwrap_or_default()
        .into_iter()
        .find(|(p, c, _)| p.id() == plugin_id && c.id == contrib_id);

    let outcome = match entry {
        Some((pkg, contrib, _)) => match contrib.payload {
            Payload::Resource => Ok(auto_ape::EditorTabReply {
                title: None,
                view: tabs
                    .lock()
                    .unwrap()
                    .get_view(tab_id)
                    .and_then(|s| s.view)
                    .unwrap_or(auto_ape::UiNode::Divider),
                state: Some(req.state),
                host_action: None,
            }),
            Payload::Source | Payload::Abc => {
                #[cfg(feature = "ape-av")]
                {
                    store
                        .read_contribution_payload(pkg, &contrib)
                        .and_then(|bytes| {
                            auto_ape::EditorTabCodeRunner::prepare(contrib.payload, &bytes)
                        })
                        .and_then(|runner| {
                            runner.run_with_cancel(
                                &req,
                                &auto_ape::EditorTabExecConfig::default(),
                                &cancel,
                            )
                        })
                }
                #[cfg(not(feature = "ape-av"))]
                {
                    let _ = (pkg, &cancel);
                    Err(auto_ape::Error::Compatibility(
                        "AV provider not enabled".into(),
                    ))
                }
            }
            Payload::TreesitterQuery => Err(auto_ape::Error::Compatibility(
                "treesitter_query not supported".into(),
            )),
        },
        None => Err(auto_ape::Error::Permission(
            "editor tab contribution revoked or uninstalled".into(),
        )),
    };

    let mut mgr = tabs.lock().unwrap();
    let _ = mgr.commit_async_result(tab_id, req_gen, outcome);
    match mgr.get_view(tab_id) {
        Some(snap) => tab_snapshot_json(&snap),
        None => tab_err_json(tab_id, auto_ape::TabInstanceStatus::Closed, "tab closed"),
    }
}

pub(super) fn run_ape_tab_close_with_tabs(
    tabs: &Mutex<auto_ape::EditorTabManager>,
    tab_id: &str,
) -> String {
    let closed = tabs.lock().unwrap().close_tab(tab_id);
    serde_json::json!({
        "ok": closed,
        "tab_id": tab_id,
        "closed": closed,
        "err": if closed { "" } else { "tab not found" },
    })
    .to_string()
}

pub(super) fn run_ape_tab_view_with_tabs(
    tabs: &Mutex<auto_ape::EditorTabManager>,
    tab_id: &str,
) -> String {
    match tabs.lock().unwrap().get_view(tab_id) {
        Some(snap) => tab_snapshot_json(&snap),
        None => tab_err_json(tab_id, auto_ape::TabInstanceStatus::Closed, "tab not found"),
    }
}

pub(super) fn ape_tab_open_json(plugin_id: &str, tab_type: &str, init_json: &str) -> String {
    let Some(h) = host() else {
        return tab_err_json(
            "",
            auto_ape::TabInstanceStatus::Closed,
            "ape host disabled",
        );
    };
    let catalog = h
        .store
        .catalog()
        .unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
    run_ape_tab_open_with_store(&h.store, &catalog, &h.tabs, plugin_id, tab_type, init_json)
}

pub(super) fn ape_tab_event_json(tab_id: &str, action: &str, payload_json: &str) -> String {
    let Some(h) = host() else {
        return tab_err_json(
            tab_id,
            auto_ape::TabInstanceStatus::Closed,
            "ape host disabled",
        );
    };
    let catalog = h
        .store
        .catalog()
        .unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
    run_ape_tab_event_with_store(&h.store, &catalog, &h.tabs, tab_id, action, payload_json)
}

pub(super) fn ape_tab_close_json(tab_id: &str) -> String {
    let Some(h) = host() else {
        return serde_json::json!({
            "ok": false,
            "tab_id": tab_id,
            "closed": false,
            "err": "ape host disabled",
        })
        .to_string();
    };
    run_ape_tab_close_with_tabs(&h.tabs, tab_id)
}

pub(super) fn ape_tab_view_json(tab_id: &str) -> String {
    let Some(h) = host() else {
        return tab_err_json(
            tab_id,
            auto_ape::TabInstanceStatus::Closed,
            "ape host disabled",
        );
    };
    run_ape_tab_view_with_tabs(&h.tabs, tab_id)
}

fn default_task_allowlist() -> Vec<String> {
    if let Ok(raw) = std::env::var("AUTO_APE_TASK_ALLOWLIST") {
        let parsed: Vec<String> = raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        if !parsed.is_empty() {
            return parsed;
        }
    }
    vec![
        "auto".into(),
        "auto.exe".into(),
        "cargo".into(),
        "cargo.exe".into(),
        "git".into(),
        "git.exe".into(),
        "rustfmt".into(),
        "rustfmt.exe".into(),
    ]
}

fn task_err_json(run_id: &str, plugin_id: &str, task_id: &str, err: &str) -> String {
    serde_json::json!({
        "ok": false,
        "run_id": run_id,
        "plugin_id": plugin_id,
        "task_id": task_id,
        "status": "failed",
        "exit_code": serde_json::Value::Null,
        "chunks": [],
        "next_seq": 0,
        "output_truncated": false,
        "elapsed_ms": 0,
        "problems": [],
        "err": err,
    })
    .to_string()
}

pub(super) fn build_ape_task_catalog_json(store: &PackageStore, catalog: &Catalog) -> String {
    let entries = catalog
        .select_all_for_point(auto_ape::PROCESS_TASK_POINT)
        .unwrap_or_default();
    let mut tasks = Vec::new();
    for (pkg, contrib, _) in entries {
        if contrib.payload != Payload::Resource {
            continue;
        }
        let Ok(bytes) = store.read_contribution_payload(pkg, &contrib) else {
            continue;
        };
        let Ok(specs) = auto_ape::parse_task_specs_resource(&bytes) else {
            continue;
        };
        for spec in specs {
            tasks.push(serde_json::json!({
                "plugin_id": pkg.id(),
                "contrib_id": contrib.id,
                "id": spec.id,
                "title": spec.title,
                "command": spec.command,
                "problem_matcher": spec.problem_matcher,
            }));
        }
    }
    serde_json::json!({
        "tasks": tasks,
        "err": "",
    })
    .to_string()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_ape_task_run_with_store(
    store: &PackageStore,
    catalog: &Catalog,
    tasks: &Mutex<auto_ape::TaskManager>,
    plugin_id: &str,
    task_id: &str,
    args_json: &str,
    workspace_root: &str,
    allowlist: &[&str],
    resolved_binary: Option<&Path>,
) -> String {
    let extra_args: Vec<String> = if args_json.trim().is_empty() {
        Vec::new()
    } else {
        match serde_json::from_str(args_json) {
            Ok(v) => v,
            Err(err) => {
                return task_err_json("", plugin_id, task_id, &format!("invalid args_json: {err}"))
            }
        }
    };
    let entries = catalog
        .select_all_for_point(auto_ape::PROCESS_TASK_POINT)
        .unwrap_or_default();
    for (pkg, contrib, gen) in entries {
        if pkg.id() != plugin_id {
            continue;
        }
        let Some(granted) = catalog.granted_permissions(pkg.id()) else {
            return task_err_json("", plugin_id, task_id, "missing granted permissions");
        };
        if let Err(err) = auto_ape::require_capability(granted, auto_ape::CAP_PROCESS_TASK) {
            return task_err_json("", plugin_id, task_id, &err.to_string());
        }
        let Ok(bytes) = store.read_contribution_payload(pkg, &contrib) else {
            return task_err_json("", plugin_id, task_id, "failed to read tasks.json");
        };
        let specs = match auto_ape::parse_task_specs_resource(&bytes) {
            Ok(s) => s,
            Err(err) => return task_err_json("", plugin_id, task_id, &err.to_string()),
        };
        if let Some(spec) = specs.into_iter().find(|s| s.id == task_id) {
            let mut mgr = tasks.lock().unwrap();
            return match mgr.spawn_task(
                pkg.id(),
                gen,
                &spec,
                &extra_args,
                granted,
                Some(allowlist),
                resolved_binary,
                Path::new(workspace_root),
            ) {
                Ok(snap) => serde_json::to_string(&snap)
                    .unwrap_or_else(|e| task_err_json("", plugin_id, task_id, &e.to_string())),
                Err(err) => task_err_json("", plugin_id, task_id, &err.to_string()),
            };
        }
    }
    task_err_json(
        "",
        plugin_id,
        task_id,
        &format!("authorized process.task/v1 `{plugin_id}:{task_id}` not found"),
    )
}

pub(super) fn run_ape_task_poll_with_tasks(
    tasks: &Mutex<auto_ape::TaskManager>,
    run_id: &str,
    since_seq: u64,
) -> String {
    match tasks.lock().unwrap().poll_task(run_id, since_seq) {
        Some(snap) => serde_json::to_string(&snap)
            .unwrap_or_else(|e| task_err_json(run_id, "", "", &e.to_string())),
        None => task_err_json(run_id, "", "", "task run not found"),
    }
}

pub(super) fn run_ape_task_cancel_with_tasks(
    tasks: &Mutex<auto_ape::TaskManager>,
    run_id: &str,
) -> String {
    let cancelled = tasks.lock().unwrap().cancel_task(run_id);
    serde_json::json!({
        "ok": cancelled,
        "run_id": run_id,
        "cancelled": cancelled,
        "err": if cancelled { "" } else { "task run not found" },
    })
    .to_string()
}

pub(super) fn ape_task_catalog_json() -> String {
    let Some(h) = host() else {
        return "{\"tasks\":[],\"err\":\"\"}".to_string();
    };
    let catalog = h
        .store
        .catalog()
        .unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
    build_ape_task_catalog_json(&h.store, &catalog)
}

pub(super) fn ape_task_run_json(
    plugin_id: &str,
    task_id: &str,
    args_json: &str,
    workspace_root: &str,
) -> String {
    let Some(h) = host() else {
        return task_err_json("", plugin_id, task_id, "ape host disabled");
    };
    let catalog = h
        .store
        .catalog()
        .unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
    let owned = default_task_allowlist();
    let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
    run_ape_task_run_with_store(
        &h.store,
        &catalog,
        &h.tasks,
        plugin_id,
        task_id,
        args_json,
        workspace_root,
        &refs,
        None,
    )
}

pub(super) fn ape_task_poll_json(run_id: &str, since_seq: u64) -> String {
    let Some(h) = host() else {
        return task_err_json(run_id, "", "", "ape host disabled");
    };
    run_ape_task_poll_with_tasks(&h.tasks, run_id, since_seq)
}

pub(super) fn ape_task_cancel_json(run_id: &str) -> String {
    let Some(h) = host() else {
        return serde_json::json!({
            "ok": false,
            "run_id": run_id,
            "cancelled": false,
            "err": "ape host disabled",
        })
        .to_string();
    };
    run_ape_task_cancel_with_tasks(&h.tasks, run_id)
}

pub(super) fn select_editor_view_package(
    catalog: &Catalog,
    point: &str,
    lang: &str,
) -> Option<(Package, auto_ape::Contribution, u64)> {
    let entries = catalog.select_all_for_point(point).ok()?;
    let ext_opt = suffix(lang).or_else(|| lang.starts_with('.').then_some(lang));
    if let Some(ext) = ext_opt {
        if let Some((pkg, contrib, gen)) = entries.iter().find(|(_, c, _)| c.matches_suffix(ext)) {
            return Some(((*pkg).clone(), contrib.clone(), *gen));
        }
    }
    let basename = lang
        .strip_prefix("ape:")
        .unwrap_or(lang)
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(lang)
        .to_ascii_lowercase();
    if basename == "dockerfile" || basename.starts_with("dockerfile.") {
        if let Some((pkg, contrib, gen)) = entries
            .iter()
            .find(|(_, c, _)| c.language.as_deref() == Some("dockerfile"))
        {
            return Some(((*pkg).clone(), contrib.clone(), *gen));
        }
    }
    if let Some((pkg, contrib, gen)) = entries
        .iter()
        .find(|(_, c, _)| c.language.as_deref() == Some(lang))
    {
        return Some(((*pkg).clone(), contrib.clone(), *gen));
    }
    if let Some((pkg, contrib, gen)) = entries
        .iter()
        .find(|(_, c, _)| c.language.as_deref() == Some("all"))
    {
        return Some(((*pkg).clone(), contrib.clone(), *gen));
    }
    None
}

fn syntax_viewport_err_json(key: &str, start_line: usize, err: &str) -> String {
    serde_json::json!({
        "ok": false,
        "key": key,
        "plugin_id": "",
        "generation": 0,
        "revision": 0,
        "start_line": start_line,
        "tokens": [],
        "next_state": serde_json::Value::Null,
        "err": err,
    })
    .to_string()
}

fn folding_err_json(key: &str, err: &str) -> String {
    serde_json::json!({
        "ok": false,
        "key": key,
        "plugin_id": "",
        "generation": 0,
        "revision": 0,
        "ranges": [],
        "err": err,
    })
    .to_string()
}

fn decorations_err_json(key: &str, err: &str) -> String {
    serde_json::json!({
        "ok": false,
        "key": key,
        "plugin_id": "",
        "generation": 0,
        "revision": 0,
        "items": [],
        "err": err,
    })
    .to_string()
}

pub(crate) fn run_ape_syntax_viewport_with_core(
    store: &PackageStore,
    catalog: &Catalog,
    core: &CodeEditorCore,
    key: &str,
    start_line: usize,
    end_line: usize,
    carry_state: &str,
) -> String {
    let (revision, lang, clamped_start, _total_lines, text) =
        core.viewport_slice(start_line, end_line);
    let full_text = core.text();
    if full_text.len() <= super::ape_parser::MAX_APG_INCREMENTAL_BYTES {
        if let Some((plugin_id, generation, bundle)) =
            super::ape_parser::load_or_get_apg_bundle(store, catalog, &lang)
        {
            if bundle.highlights.is_some() {
                if let Some((diags, Some(tokens))) = super::ape_parser::with_buffer_parser(
                    key,
                    &core.ape_parser_meta,
                    store,
                    catalog,
                    &plugin_id,
                    generation,
                    revision,
                    &full_text,
                    bundle,
                    |state| {
                        (
                            state.extract_syntax_diagnostics(),
                            state.highlight_viewport(clamped_start, end_line, &text),
                        )
                    },
                ) {
                    let _ = core.set_ape_diagnostics(generation, diags);
                    return serde_json::json!({
                        "ok": true,
                        "key": key,
                        "plugin_id": plugin_id,
                        "generation": generation,
                        "revision": revision,
                        "start_line": clamped_start,
                        "source": "apg_cst",
                        "tokens": tokens,
                        "next_state": "",
                        "err": "",
                    })
                    .to_string();
                }
            }
        }
    }
    let Some((pkg, contrib, generation)) =
        select_editor_view_package(catalog, auto_ape::SYNTAX_V2_POINT, &lang)
    else {
        return syntax_viewport_err_json(key, clamped_start, "no active editor.syntax/v2 plugin");
    };
    let Ok(bytes) = store.read_contribution_payload(&pkg, &contrib) else {
        return syntax_viewport_err_json(key, clamped_start, "failed to read syntax_v2 payload");
    };
    let Ok(provider) = auto_ape::ViewportSyntaxProvider::prepare(contrib.payload, &bytes) else {
        return syntax_viewport_err_json(key, clamped_start, "failed to prepare editor.syntax/v2");
    };
    let req = auto_ape::ViewportSyntaxRequest {
        document_revision: revision,
        language: lang,
        start_line: clamped_start,
        text,
        carry_state: if carry_state.is_empty() {
            None
        } else {
            Some(carry_state.to_string())
        },
    };
    match provider.highlight_viewport_with_cancel(&req, &AtomicBool::new(false)) {
        Ok(resp) => serde_json::json!({
            "ok": true,
            "key": key,
            "plugin_id": pkg.id(),
            "generation": generation,
            "revision": resp.document_revision,
            "start_line": resp.start_line,
            "tokens": resp.tokens,
            "next_state": resp.next_state,
            "err": "",
        })
        .to_string(),
        Err(e) => syntax_viewport_err_json(key, clamped_start, &e.to_string()),
    }
}

pub(crate) fn run_ape_folding_with_core(
    store: &PackageStore,
    catalog: &Catalog,
    core: &CodeEditorCore,
    key: &str,
    start_line: usize,
    end_line: usize,
) -> String {
    let (revision, lang, clamped_start, total_lines, text) =
        core.viewport_slice(start_line, end_line);
    let full_text = core.text();
    if full_text.len() <= super::ape_parser::MAX_APG_INCREMENTAL_BYTES {
        if let Some((plugin_id, generation, bundle)) =
            super::ape_parser::load_or_get_apg_bundle(store, catalog, &lang)
        {
            if bundle.folds.is_some() {
                if let Some(Some(ranges)) = super::ape_parser::with_buffer_parser(
                    key,
                    &core.ape_parser_meta,
                    store,
                    catalog,
                    &plugin_id,
                    generation,
                    revision,
                    &full_text,
                    bundle,
                    |state| state.extract_folds(),
                ) {
                    let fold_regions: Vec<crate::ui::code_editor::core::fold::FoldRegion> = ranges
                        .iter()
                        .map(|r| crate::ui::code_editor::core::fold::FoldRegion {
                            opener: r.start_line,
                            end: r.end_line,
                        })
                        .collect();
                    core.set_ape_fold_regions(generation, revision, fold_regions);
                    return serde_json::json!({
                        "ok": true,
                        "key": key,
                        "plugin_id": plugin_id,
                        "generation": generation,
                        "revision": revision,
                        "source": "apg_cst",
                        "ranges": ranges,
                        "err": "",
                    })
                    .to_string();
                }
            }
        }
    }
    let Some((pkg, contrib, generation)) =
        select_editor_view_package(catalog, auto_ape::FOLDING_POINT, &lang)
    else {
        core.clear_ape_fold_regions();
        return folding_err_json(key, "no active editor.folding/v1 plugin");
    };
    let Ok(bytes) = store.read_contribution_payload(&pkg, &contrib) else {
        core.clear_ape_fold_regions();
        return folding_err_json(key, "failed to read folding payload");
    };
    let Ok(provider) = auto_ape::FoldingProvider::prepare(contrib.payload, &bytes) else {
        core.clear_ape_fold_regions();
        return folding_err_json(key, "failed to prepare editor.folding/v1");
    };
    let req = auto_ape::FoldingRequest {
        document_revision: revision,
        language: lang,
        start_line: clamped_start,
        total_lines,
        text,
    };
    match provider.fold_with_cancel(&req, &AtomicBool::new(false)) {
        Ok(resp) => {
            let fold_regions: Vec<crate::ui::code_editor::core::fold::FoldRegion> = resp
                .ranges
                .iter()
                .map(|r| crate::ui::code_editor::core::fold::FoldRegion {
                    opener: r.start_line,
                    end: r.end_line,
                })
                .collect();
            core.set_ape_fold_regions(generation, revision, fold_regions);
            serde_json::json!({
                "ok": true,
                "key": key,
                "plugin_id": pkg.id(),
                "generation": generation,
                "revision": resp.document_revision,
                "ranges": resp.ranges,
                "err": "",
            })
            .to_string()
        }
        Err(e) => {
            core.clear_ape_fold_regions();
            folding_err_json(key, &e.to_string())
        }
    }
}

pub(crate) fn run_ape_decorations_with_core(
    store: &PackageStore,
    catalog: &Catalog,
    core: &CodeEditorCore,
    key: &str,
    start_line: usize,
    end_line: usize,
) -> String {
    let (revision, lang, clamped_start, total_lines, text) =
        core.viewport_slice(start_line, end_line);
    let clamped_end = if end_line == 0 {
        total_lines
    } else {
        end_line.min(total_lines).max(clamped_start)
    };
    let Some((pkg, contrib, generation)) =
        select_editor_view_package(catalog, auto_ape::DECORATION_POINT, &lang)
    else {
        core.clear_ape_decorations();
        return decorations_err_json(key, "no active editor.decoration/v1 plugin");
    };
    let Ok(bytes) = store.read_contribution_payload(&pkg, &contrib) else {
        core.clear_ape_decorations();
        return decorations_err_json(key, "failed to read decoration payload");
    };
    let Ok(provider) = auto_ape::DecorationProvider::prepare(contrib.payload, &bytes) else {
        core.clear_ape_decorations();
        return decorations_err_json(key, "failed to prepare editor.decoration/v1");
    };
    let req = auto_ape::DecorationRequest {
        document_revision: revision,
        language: lang,
        file_path: None,
        start_line: clamped_start,
        end_line: clamped_end,
        text,
    };
    match provider.decorate_with_cancel(&req, &AtomicBool::new(false)) {
        Ok(resp) => {
            let draws: Vec<crate::ui::code_editor::draw::DecorationDraw> = resp
                .items
                .iter()
                .map(|it| crate::ui::code_editor::draw::DecorationDraw {
                    line: it.line,
                    col_byte: it.col_byte,
                    kind: it.kind.as_str().to_string(),
                    text: it.text.clone(),
                    tone: it.tone.as_str().to_string(),
                    hover: it.hover.clone(),
                    action_id: it.action_id.clone(),
                })
                .collect();
            core.set_ape_decorations(generation, revision, draws);
            serde_json::json!({
                "ok": true,
                "key": key,
                "plugin_id": pkg.id(),
                "generation": generation,
                "revision": resp.document_revision,
                "items": resp.items,
                "err": "",
            })
            .to_string()
        }
        Err(e) => {
            core.clear_ape_decorations();
            decorations_err_json(key, &e.to_string())
        }
    }
}

pub(super) fn ape_syntax_viewport_json(
    key: &str,
    start_line: usize,
    end_line: usize,
    carry_state: &str,
) -> String {
    let Some(h) = host() else {
        return syntax_viewport_err_json(key, start_line, "ape host disabled");
    };
    let norm = super::normalize_payload_key(key);
    let Some(core) = super::CODE_EDITORS.lock().unwrap().get(&norm).cloned() else {
        return syntax_viewport_err_json(key, start_line, "editor not found");
    };
    let catalog = h
        .store
        .catalog()
        .unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
    run_ape_syntax_viewport_with_core(&h.store, &catalog, &core, key, start_line, end_line, carry_state)
}

pub(super) fn ape_folding_json(key: &str, start_line: usize, end_line: usize) -> String {
    let Some(h) = host() else {
        return folding_err_json(key, "ape host disabled");
    };
    let norm = super::normalize_payload_key(key);
    let Some(core) = super::CODE_EDITORS.lock().unwrap().get(&norm).cloned() else {
        return folding_err_json(key, "editor not found");
    };
    let catalog = h
        .store
        .catalog()
        .unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
    run_ape_folding_with_core(&h.store, &catalog, &core, key, start_line, end_line)
}

pub(super) fn ape_decorations_json(key: &str, start_line: usize, end_line: usize) -> String {
    let Some(h) = host() else {
        return decorations_err_json(key, "ape host disabled");
    };
    let norm = super::normalize_payload_key(key);
    let Some(core) = super::CODE_EDITORS.lock().unwrap().get(&norm).cloned() else {
        return decorations_err_json(key, "editor not found");
    };
    let catalog = h
        .store
        .catalog()
        .unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
    run_ape_decorations_with_core(&h.store, &catalog, &core, key, start_line, end_line)
}

const DEFAULT_LSP_ALLOWLIST: &[&str] = &[
    "auto-lsp",
    "rust-analyzer",
    "pyright-langserver",
    "typescript-language-server",
];

fn ensure_editor_lsp_session(
    store: &PackageStore,
    catalog: &Catalog,
    lsp_sessions: &Mutex<auto_ape::LspSessionManager>,
    lang: &str,
    workspace_root: &Path,
    allowed_commands: Option<&[&str]>,
) -> Option<(String, String)> {
    let (pkg, contrib, generation) =
        select_editor_view_package(catalog, auto_ape::LANG_LSP_POINT, lang)?;
    let bytes = store.read_contribution_payload(&pkg, &contrib).ok()?;
    let spec: auto_ape::LspServerSpec = serde_json::from_slice(&bytes).ok()?;
    let granted = catalog.granted_permissions(pkg.id())?.clone();
    let key = auto_ape::LspSessionManager::session_key(pkg.id(), &spec.language, workspace_root);
    let mut mgr = lsp_sessions.lock().unwrap();
    mgr.ensure_session(
        pkg.id(),
        generation,
        &spec,
        &granted,
        allowed_commands,
        None,
        workspace_root,
    )
    .ok()?;
    Some((key, spec.language))
}

fn editor_doc_uri(file_path: &str, key: &str, lang: &str) -> (String, String, String) {
    let suf = suffix(lang)
        .map(|s| s.to_string())
        .or_else(|| {
            Path::new(file_path)
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| format!(".{e}"))
        })
        .unwrap_or_default();
    let uri = if file_path.trim().is_empty() {
        format!("file:///virtual/{key}")
    } else if file_path.starts_with("file://") {
        file_path.to_string()
    } else {
        auto_ape::path_to_file_uri(Path::new(file_path))
    };
    (uri, suf, lang.to_string())
}

pub(crate) fn run_ape_lsp_symbols_with_core(
    store: &PackageStore,
    catalog: &Catalog,
    lsp_sessions: &Mutex<auto_ape::LspSessionManager>,
    core: &CodeEditorCore,
    key: &str,
    file_path: &str,
    workspace_root: &Path,
    allowed_commands: Option<&[&str]>,
) -> String {
    let rev = core.revision();
    let lang = core.config().lang;
    let text = core.text();
    crate::ui::frame_bench::m6_note_ape_text_read();
    let (uri, suf, lang_id) = editor_doc_uri(file_path, key, &lang);

    if let Some((session_key, lsp_lang)) = ensure_editor_lsp_session(
        store,
        catalog,
        lsp_sessions,
        &lang,
        workspace_root,
        allowed_commands,
    ) {
        let mut mgr = lsp_sessions.lock().unwrap();
        if mgr
            .sync_document(&session_key, &uri, &lsp_lang, rev as i64, &text)
            .is_ok()
        {
            if let Some(proc) = mgr.get_mut(&session_key) {
                if let Ok(symbols) = proc.document_symbols(&uri) {
                    let outline = auto_ape::project_lsp_symbols_to_outline(&text, &symbols);
                    return serde_json::json!({
                        "ok": true,
                        "key": key,
                        "file_path": file_path,
                        "source": "lsp",
                        "symbols": symbols,
                        "outline": outline,
                        "err": "",
                    })
                    .to_string();
                }
            }
        }
    }

    // Tier 1 (`tier_a` via SYM1) -> Tier 0 (`apg_cst` via OUT1) before flat JSON fallback.
    if text.len() <= super::ape_parser::MAX_APG_INCREMENTAL_BYTES {
        if let Some((plugin_id, generation, bundle)) =
            super::ape_parser::load_or_get_apg_bundle(store, catalog, &lang)
        {
            if bundle.symbols.is_some() {
                if let Some((symbols, outline)) = super::ape_parser::tier_a_sync_and_symbols(
                    key,
                    &core.ape_parser_meta,
                    store,
                    catalog,
                    &plugin_id,
                    generation,
                    rev,
                    &uri,
                    workspace_root,
                    &text,
                    Arc::clone(&bundle),
                ) {
                    return serde_json::json!({
                        "ok": true,
                        "key": key,
                        "file_path": file_path,
                        "plugin_id": plugin_id,
                        "generation": generation,
                        "source": "tier_a",
                        "symbols": symbols,
                        "outline": outline,
                        "err": "",
                    })
                    .to_string();
                }
            }
            if bundle.outline.is_some() {
                if let Some(Some((symbols, outline))) = super::ape_parser::with_buffer_parser(
                    key,
                    &core.ape_parser_meta,
                    store,
                    catalog,
                    &plugin_id,
                    generation,
                    rev,
                    &text,
                    bundle,
                    |state| state.extract_outline(),
                ) {
                    return serde_json::json!({
                        "ok": true,
                        "key": key,
                        "file_path": file_path,
                        "plugin_id": plugin_id,
                        "generation": generation,
                        "source": "apg_cst",
                        "symbols": symbols,
                        "outline": outline,
                        "err": "",
                    })
                    .to_string();
                }
            }
        }
    }

    // Syntax outline fallback (dual-track)
    let fallback_key = if !suf.is_empty() {
        suf.as_str()
    } else {
        lang_id.as_str()
    };
    if let Some((pkg, contrib, _)) =
        select_editor_view_package(catalog, auto_ape::OUTLINE_POINT, fallback_key)
    {
        if let Ok(bytes) = store.read_contribution_payload(&pkg, &contrib) {
            if let Ok(prov) = auto_ape::OutlineProvider::prepare(contrib.payload, &bytes) {
                if let Ok(outline) = prov.outline(&text) {
                    return serde_json::json!({
                        "ok": true,
                        "key": key,
                        "file_path": file_path,
                        "source": "syntax_fallback",
                        "symbols": [],
                        "outline": outline,
                        "err": "",
                    })
                    .to_string();
                }
            }
        }
    }

    serde_json::json!({
        "ok": true,
        "key": key,
        "file_path": file_path,
        "source": "none",
        "symbols": [],
        "outline": [],
        "err": "",
    })
    .to_string()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_ape_lsp_navigate_with_core(
    store: &PackageStore,
    catalog: &Catalog,
    lsp_sessions: &Mutex<auto_ape::LspSessionManager>,
    core: &CodeEditorCore,
    key: &str,
    file_path: &str,
    mode: &str,
    line: usize,
    col: usize,
    workspace_root: &Path,
    allowed_commands: Option<&[&str]>,
) -> String {
    if mode != "definition" && mode != "references" && mode != "hover" {
        return serde_json::json!({
            "ok": false,
            "key": key,
            "file_path": file_path,
            "mode": mode,
            "locations": [],
            "err": format!("unsupported navigate mode: {mode}"),
        })
        .to_string();
    }
    let rev = core.revision();
    let lang = core.config().lang;
    let text = core.text();
    crate::ui::frame_bench::m6_note_ape_text_read();
    let (uri, _, _) = editor_doc_uri(file_path, key, &lang);
    if mode != "hover" {
        if let Some((session_key, lsp_lang)) = ensure_editor_lsp_session(
            store,
            catalog,
            lsp_sessions,
            &lang,
            workspace_root,
            allowed_commands,
        ) {
            let mut mgr = lsp_sessions.lock().unwrap();
            if mgr
                .sync_document(&session_key, &uri, &lsp_lang, rev as i64, &text)
                .is_ok()
            {
                let pos = auto_ape::LspPosition {
                    line: line as u32,
                    character: col as u32,
                };
                let res = match mgr.get_mut(&session_key) {
                    Some(proc) if mode == "definition" => proc.definition(&uri, pos),
                    Some(proc) => proc.references(&uri, pos, true),
                    None => Err(auto_ape::Error::Resource("lsp session missing".into())),
                };
                if let Ok(locations) = res {
                    return serde_json::json!({
                        "ok": true,
                        "key": key,
                        "file_path": file_path,
                        "mode": mode,
                        "source": "lsp",
                        "locations": locations,
                        "err": "",
                    })
                    .to_string();
                }
            }
        }
    }

    // Tier 1 default main track / fallback: in-process WorkspaceSymbolIndex (`SYM1`).
    if text.len() <= super::ape_parser::MAX_APG_INCREMENTAL_BYTES {
        if let Some((plugin_id, generation, bundle)) =
            super::ape_parser::load_or_get_apg_bundle(store, catalog, &lang)
        {
            if bundle.symbols.is_some() {
                if let Some((locations, hover)) = super::ape_parser::tier_a_navigate(
                    key,
                    &core.ape_parser_meta,
                    store,
                    catalog,
                    &plugin_id,
                    generation,
                    rev,
                    &uri,
                    workspace_root,
                    &text,
                    bundle,
                    mode,
                    line,
                    col,
                ) {
                    return serde_json::json!({
                        "ok": true,
                        "key": key,
                        "file_path": file_path,
                        "mode": mode,
                        "source": "tier_a",
                        "locations": locations,
                        "hover": hover,
                        "err": "",
                    })
                    .to_string();
                }
            }
        }
    }

    serde_json::json!({
        "ok": false,
        "key": key,
        "file_path": file_path,
        "mode": mode,
        "locations": [],
        "err": "no active language.lsp/v1 session or tier_a symbols",
    })
    .to_string()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_ape_lsp_format_with_core(
    store: &PackageStore,
    catalog: &Catalog,
    lsp_sessions: &Mutex<auto_ape::LspSessionManager>,
    core: &CodeEditorCore,
    key: &str,
    file_path: &str,
    tab_size: u32,
    insert_spaces: bool,
    workspace_root: &Path,
    allowed_commands: Option<&[&str]>,
) -> String {
    let rev = core.revision();
    let lang = core.config().lang;
    let text = core.text();
    crate::ui::frame_bench::m6_note_ape_text_read();
    let (uri, _, _) = editor_doc_uri(file_path, key, &lang);
    let Some((session_key, lsp_lang)) = ensure_editor_lsp_session(
        store,
        catalog,
        lsp_sessions,
        &lang,
        workspace_root,
        allowed_commands,
    ) else {
        return serde_json::json!({
            "ok": false,
            "key": key,
            "file_path": file_path,
            "revision": rev,
            "edits": [],
            "err": "no active language.lsp/v1 session",
        })
        .to_string();
    };
    let mut mgr = lsp_sessions.lock().unwrap();
    if let Err(e) = mgr.sync_document(&session_key, &uri, &lsp_lang, rev as i64, &text) {
        return serde_json::json!({
            "ok": false,
            "key": key,
            "file_path": file_path,
            "revision": rev,
            "edits": [],
            "err": e.to_string(),
        })
        .to_string();
    }
    let res = match mgr.get_mut(&session_key) {
        Some(proc) => proc.formatting(&uri, tab_size.max(1), insert_spaces, &text, rev),
        None => Err(auto_ape::Error::Resource("lsp session missing".into())),
    };
    match res {
        Ok(batch) => serde_json::json!({
            "ok": true,
            "key": key,
            "file_path": file_path,
            "revision": batch.base_revision,
            "edits": batch.edits,
            "err": "",
        })
        .to_string(),
        Err(e) => serde_json::json!({
            "ok": false,
            "key": key,
            "file_path": file_path,
            "revision": rev,
            "edits": [],
            "err": e.to_string(),
        })
        .to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_ape_doc_event_with_core(
    catalog: &Catalog,
    lsp_sessions: &Mutex<auto_ape::LspSessionManager>,
    doc_events: &Mutex<auto_ape::DocumentEventDispatcher>,
    core: &CodeEditorCore,
    key: &str,
    kind_raw: &str,
    file_path: &str,
    workspace_root: &Path,
) -> String {
    run_ape_doc_event_with_store(
        None,
        catalog,
        lsp_sessions,
        doc_events,
        core,
        key,
        kind_raw,
        file_path,
        workspace_root,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_ape_doc_event_with_store(
    store: Option<&PackageStore>,
    catalog: &Catalog,
    lsp_sessions: &Mutex<auto_ape::LspSessionManager>,
    doc_events: &Mutex<auto_ape::DocumentEventDispatcher>,
    core: &CodeEditorCore,
    key: &str,
    kind_raw: &str,
    file_path: &str,
    workspace_root: &Path,
) -> String {
    let Ok(kind) = auto_ape::DocumentEventKind::parse(kind_raw) else {
        return serde_json::json!({
            "ok": false,
            "key": key,
            "kind": kind_raw,
            "file_path": file_path,
            "revision": 0,
            "dispatched_plugins": [],
            "lsp_notified": false,
            "tier_a_synced": false,
            "stale_skipped": false,
            "debounced": false,
            "err": format!("unknown document event kind: {kind_raw}"),
        })
        .to_string();
    };
    let rev = core.revision();
    let lang = core.config().lang;
    let text_bytes = core.byte_len();
    let (uri, suf, _) = editor_doc_uri(file_path, key, &lang);
    let outcome = doc_events.lock().unwrap().dispatch(
        catalog,
        &auto_ape::DocumentEvent {
            kind,
            uri: uri.clone(),
            language: lang.clone(),
            suffix: suf,
            revision: rev,
            text_bytes,
        },
    );
    let mut lsp_notified = false;
    let mut tier_a_synced = false;
    // PLAN-037 T-07: materialize `core.text()` lazily and at most once, only
    // when an active Tier-A parser or LSP consumer actually needs the body.
    let mut lazy_text: Option<String> = None;
    fn read_lazy_text<'a>(slot: &'a mut Option<String>, core: &CodeEditorCore) -> &'a str {
        slot.get_or_insert_with(|| {
            crate::ui::frame_bench::m6_note_ape_text_read();
            core.text()
        })
        .as_str()
    }
    if !outcome.stale_skipped && !outcome.debounced {
        if let Some(st) = store {
            if super::ape_parser::needs_tier_a_text(st, catalog, &lang, text_bytes, kind) {
                let text = read_lazy_text(&mut lazy_text, core);
                tier_a_synced = super::ape_parser::tier_a_on_doc_event(
                    st,
                    catalog,
                    key,
                    &core.ape_parser_meta,
                    kind,
                    &uri,
                    workspace_root,
                    &lang,
                    rev,
                    text,
                );
            } else if kind == auto_ape::DocumentEventKind::DidClose {
                tier_a_synced = super::ape_parser::tier_a_on_doc_event(
                    st,
                    catalog,
                    key,
                    &core.ape_parser_meta,
                    kind,
                    &uri,
                    workspace_root,
                    &lang,
                    rev,
                    "",
                );
            }
        }
        if let Some((pkg, _, _)) =
            select_editor_view_package(catalog, auto_ape::LANG_LSP_POINT, &lang)
        {
            let sk = auto_ape::LspSessionManager::session_key(pkg.id(), &lang, workspace_root);
            let mut mgr = lsp_sessions.lock().unwrap();
            match kind {
                auto_ape::DocumentEventKind::DidOpen | auto_ape::DocumentEventKind::DidChange => {
                    let text = read_lazy_text(&mut lazy_text, core);
                    if mgr.sync_document(&sk, &uri, &lang, rev as i64, text).is_ok() {
                        lsp_notified = true;
                    }
                }
                auto_ape::DocumentEventKind::DidSave => {
                    let text = read_lazy_text(&mut lazy_text, core);
                    if mgr.notify_save(&sk, &uri, Some(text)).unwrap_or(false) {
                        lsp_notified = true;
                    }
                }
                auto_ape::DocumentEventKind::DidClose => {
                    if mgr.notify_close(&sk, &uri).unwrap_or(false) {
                        lsp_notified = true;
                    }
                }
            }
        }
    }
    let ape_text_reads = u64::from(lazy_text.is_some());
    if crate::ui::frame_bench::segments_gate() {
        let (doc_id, gen) = core.m5_identity();
        let _ = crate::ui::frame_bench::m6_take_ape_text_reads();
        let extra = format!(",\"ape_text_reads\":{ape_text_reads}");
        crate::ui::frame_bench::emit_m6_perf_event(
            "ape_dispatch", "main", doc_id, gen, 0, rev, 0, &extra,
        );
    }
    serde_json::json!({
        "ok": true,
        "key": key,
        "kind": kind.as_str(),
        "file_path": file_path,
        "revision": rev,
        "dispatched_plugins": outcome.dispatched_plugins,
        "lsp_notified": lsp_notified,
        "tier_a_synced": tier_a_synced,
        "stale_skipped": outcome.stale_skipped,
        "debounced": outcome.debounced,
        "err": "",
    })
    .to_string()
}

pub(super) fn ape_lsp_symbols_json(key: &str, file_path: &str) -> String {
    let Some(h) = host() else {
        return serde_json::json!({
            "ok": false,
            "key": key,
            "file_path": file_path,
            "source": "none",
            "symbols": [],
            "outline": [],
            "err": "ape host disabled",
        })
        .to_string();
    };
    let norm = super::normalize_payload_key(key);
    let Some(core) = super::CODE_EDITORS.lock().unwrap().get(&norm).cloned() else {
        return serde_json::json!({
            "ok": false,
            "key": key,
            "file_path": file_path,
            "source": "none",
            "symbols": [],
            "outline": [],
            "err": "editor not found",
        })
        .to_string();
    };
    let catalog = h
        .store
        .catalog()
        .unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
    let ws = std::env::current_dir().unwrap_or_else(|_| h.root.clone());
    run_ape_lsp_symbols_with_core(
        &h.store,
        &catalog,
        &h.lsp_sessions,
        &core,
        key,
        file_path,
        &ws,
        Some(DEFAULT_LSP_ALLOWLIST),
    )
}

pub(super) fn ape_lsp_navigate_json(
    key: &str,
    file_path: &str,
    mode: &str,
    line: usize,
    col: usize,
) -> String {
    let Some(h) = host() else {
        return serde_json::json!({
            "ok": false,
            "key": key,
            "file_path": file_path,
            "mode": mode,
            "locations": [],
            "err": "ape host disabled",
        })
        .to_string();
    };
    let norm = super::normalize_payload_key(key);
    let Some(core) = super::CODE_EDITORS.lock().unwrap().get(&norm).cloned() else {
        return serde_json::json!({
            "ok": false,
            "key": key,
            "file_path": file_path,
            "mode": mode,
            "locations": [],
            "err": "editor not found",
        })
        .to_string();
    };
    let catalog = h
        .store
        .catalog()
        .unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
    let ws = std::env::current_dir().unwrap_or_else(|_| h.root.clone());
    run_ape_lsp_navigate_with_core(
        &h.store,
        &catalog,
        &h.lsp_sessions,
        &core,
        key,
        file_path,
        mode,
        line,
        col,
        &ws,
        Some(DEFAULT_LSP_ALLOWLIST),
    )
}

pub(super) fn ape_lsp_format_json(
    key: &str,
    file_path: &str,
    tab_size: u32,
    insert_spaces: bool,
) -> String {
    let Some(h) = host() else {
        return serde_json::json!({
            "ok": false,
            "key": key,
            "file_path": file_path,
            "revision": 0,
            "edits": [],
            "err": "ape host disabled",
        })
        .to_string();
    };
    let norm = super::normalize_payload_key(key);
    let Some(core) = super::CODE_EDITORS.lock().unwrap().get(&norm).cloned() else {
        return serde_json::json!({
            "ok": false,
            "key": key,
            "file_path": file_path,
            "revision": 0,
            "edits": [],
            "err": "editor not found",
        })
        .to_string();
    };
    let catalog = h
        .store
        .catalog()
        .unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
    let ws = std::env::current_dir().unwrap_or_else(|_| h.root.clone());
    run_ape_lsp_format_with_core(
        &h.store,
        &catalog,
        &h.lsp_sessions,
        &core,
        key,
        file_path,
        tab_size,
        insert_spaces,
        &ws,
        Some(DEFAULT_LSP_ALLOWLIST),
    )
}

pub(super) fn ape_doc_event_json(key: &str, kind: &str, file_path: &str) -> String {
    let norm = super::normalize_payload_key(key);
    let canonical_key = super::shared_doc::resolve_doc_key(&norm);
    let Some(h) = host() else {
        return serde_json::json!({
            "ok": false,
            "key": canonical_key,
            "kind": kind,
            "file_path": file_path,
            "revision": 0,
            "dispatched_plugins": [],
            "lsp_notified": false,
            "stale_skipped": false,
            "debounced": false,
            "err": "ape host disabled",
        })
        .to_string();
    };
    let Some(core) = super::shared_doc::resolve_doc_core(&norm) else {
        return serde_json::json!({
            "ok": false,
            "key": canonical_key,
            "kind": kind,
            "file_path": file_path,
            "revision": 0,
            "dispatched_plugins": [],
            "lsp_notified": false,
            "stale_skipped": false,
            "debounced": false,
            "err": "editor not found",
        })
        .to_string();
    };
    let catalog = h
        .store
        .catalog()
        .unwrap_or_else(|_| h.catalog.lock().unwrap().clone());
    let ws = std::env::current_dir().unwrap_or_else(|_| h.root.clone());
    run_ape_doc_event_with_store(
        Some(&h.store),
        &catalog,
        &h.lsp_sessions,
        &h.doc_events,
        &core,
        &canonical_key,
        kind,
        file_path,
        &ws,
    )
}

fn publish_catalog_update(
    new: &Catalog,
    published: &Mutex<Catalog>,
    cancel_flags: &Mutex<HashMap<u64, Arc<AtomicBool>>>,
) {
    {
        let mut flags = cancel_flags.lock().unwrap();
        flags.retain(|generation, flag| {
            if new.is_active(*generation) {
                true
            } else {
                flag.store(true, Ordering::Release);
                false
            }
        });
    }
    *published.lock().unwrap() = new.clone();
    // Inactive tabs may never draw another frame. Release
    // their stale result and reply channel on publication.
    for editor in super::CODE_EDITORS.lock().unwrap().values() {
        editor.ape.lock().unwrap().discard_retired(new);
        editor.ape_outline.lock().unwrap().discard_retired(new);
        let retired = {
            let mut slot = editor.ape_parser_meta.lock().unwrap();
            if slot.as_ref().is_some_and(|st| st.is_retired(new)) {
                *slot = None;
                true
            } else {
                false
            }
        };
        if retired {
            editor.ape_diagnostics.lock().unwrap().clear();
        }
    }
    super::ape_parser::evict_retired_artifacts(new);
}

fn host() -> Option<&'static Host> {
    static HOST: OnceLock<Option<Host>> = OnceLock::new();
    HOST.get_or_init(|| {
        let root = std::env::var_os("AUTO_APE_ROOT")?;
        let root_path = std::path::PathBuf::from(&root);
        let host_id = std::env::var("AUTO_APE_HOST")
            .ok()
            .filter(|value| !value.trim().is_empty());
        let store = match host_id.as_deref() {
            Some(id) => PackageStore::for_host(&root_path, id).ok()?,
            None => PackageStore::new(&root_path),
        };
        let (jobs, queue) = mpsc::sync_channel(16);
        let catalog = Arc::new(Mutex::new(Catalog::default()));
        let stats = Arc::new(Mutex::new(Stats::default()));
        let cancel_flags = Arc::new(Mutex::new(HashMap::<u64, Arc<AtomicBool>>::new()));
        let tabs = Arc::new(Mutex::new(auto_ape::EditorTabManager::new()));
        let tasks = Arc::new(Mutex::new(auto_ape::TaskManager::new()));
        let lsp_sessions = Arc::new(Mutex::new(auto_ape::LspSessionManager::new()));
        let doc_events = Arc::new(Mutex::new(auto_ape::DocumentEventDispatcher::new()));

        let watch_store = store.clone();
        let watch_published = catalog.clone();
        let watch_flags = cancel_flags.clone();
        let watch_tabs = tabs.clone();
        let watch_tasks = tasks.clone();
        let watch_lsp = lsp_sessions.clone();
        std::thread::Builder::new()
            .name("auto-ape-watch".into())
            .spawn(move || {
                let mut seen_rev = u64::MAX;
                loop {
                    if let Ok(new) = watch_store.catalog() {
                        if new.revision() != seen_rev {
                            publish_catalog_update(&new, &watch_published, &watch_flags);
                            watch_tabs.lock().unwrap().reconcile_catalog(&new);
                            watch_tasks.lock().unwrap().reconcile_catalog(&new);
                            watch_lsp.lock().unwrap().reconcile_catalog(&new);
                            seen_rev = new.revision();
                        }
                    }
                    std::thread::sleep(POLL_INTERVAL);
                }
            })
            .ok()?;

        let published = catalog.clone();
        let counters = stats.clone();
        let worker_store = store.clone();
        std::thread::Builder::new()
            .name("auto-ape".into())
            .spawn(move || {
                serve_with_cancel(worker_store, &published, &counters, &cancel_flags, queue);
            })
            .ok()?;
        Some(Host {
            host_id,
            root: root_path,
            store,
            catalog,
            jobs,
            stats,
            tabs,
            tasks,
            lsp_sessions,
            doc_events,
        })
    })
    .as_ref()
}

fn line_starts(text: &str) -> Vec<usize> {
    cosmic_text::LineIter::new(text)
        .map(|(content, _)| content.start)
        .collect()
}

#[cfg(test)]
fn serve(
    store: PackageStore,
    published: &Mutex<Catalog>,
    counters: &Mutex<Stats>,
    queue: Receiver<Job>,
) {
    let flags = Mutex::new(HashMap::new());
    serve_with_cancel(store, published, counters, &flags, queue);
}

fn serve_with_cancel(
    store: PackageStore,
    published: &Mutex<Catalog>,
    counters: &Mutex<Stats>,
    cancel_flags: &Mutex<HashMap<u64, Arc<AtomicBool>>>,
    queue: Receiver<Job>,
) {
    let mut catalog = Catalog::default();
    let mut providers = HashMap::<(u64, String), Option<Arc<ActiveProvider>>>::new();
    let mut next_poll = Instant::now();
    loop {
        let now = Instant::now();
        if now >= next_poll {
            if let Ok(new) = store.catalog() {
                if new.revision() != catalog.revision() {
                    let before_live = providers.values().filter(|p| p.is_some()).count();
                    providers.retain(|(generation, _), _| new.is_active(*generation));
                    let after_live = providers.values().filter(|p| p.is_some()).count();
                    {
                        let mut stats = counters.lock().unwrap();
                        stats.dropped_providers += before_live.saturating_sub(after_live) as u64;
                        stats.live_providers = after_live;
                    }
                    publish_catalog_update(&new, published, cancel_flags);
                    catalog = new;
                }
            }
            next_poll = now + POLL_INTERVAL;
        }
        let job = match queue.recv_timeout(next_poll.saturating_duration_since(Instant::now())) {
            Ok(job) => job,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let is_active_now = published.lock().unwrap().is_active(job.stamp.generation);
        if !is_active_now {
            match job.kind {
                JobKind::Syntax(reply) => {
                    let _ = reply.send(None);
                }
                JobKind::Outline(reply) => {
                    let _ = reply.send(None);
                }
            }
            continue;
        }
        let cancel = cancel_flags
            .lock()
            .unwrap()
            .entry(job.stamp.generation)
            .or_insert_with(|| Arc::new(AtomicBool::new(false)))
            .clone();
        let provider = providers
            .entry((job.stamp.generation, job.package.point().to_string()))
            .or_insert_with(|| {
                let lang = job.package.language().to_string();
                {
                    let mut stats = counters.lock().unwrap();
                    stats.payload_reads += 1;
                    *stats.per_language_reads.entry(lang.clone()).or_insert(0) += 1;
                }
                let prep_start = Instant::now();
                let result = store.read_payload(&job.package).and_then(|bytes| {
                    if job.package.payload() == Payload::Source {
                        counters.lock().unwrap().source_compiles += 1;
                    }
                    ActiveProvider::prepare(&job.package, &bytes)
                });
                let prep_us = prep_start.elapsed().as_micros() as u64;
                match result {
                    Ok(provider) => {
                        let mut stats = counters.lock().unwrap();
                        stats.activations += 1;
                        stats.live_providers += 1;
                        *stats.per_language_activations.entry(lang.clone()).or_insert(0) += 1;
                        stats.per_language_compile_us.insert(lang, prep_us);
                        Some(Arc::new(provider))
                    }
                    Err(error) => {
                        counters.lock().unwrap().last_error = Some(error.to_string());
                        eprintln!("{error}");
                        None
                    }
                }
            })
            .clone();
        let lang = job.package.language().to_string();
        if matches!(job.package.payload(), Payload::Source | Payload::Abc) {
            counters.lock().unwrap().code_calls += 1;
        }
        match job.kind {
            JobKind::Syntax(reply) => {
                let result = provider.as_ref().and_then(|provider| {
                    let hl_start = Instant::now();
                    let outcome = provider.highlight_with_cancel(&job.text, &cancel);
                    let hl_us = hl_start.elapsed().as_micros() as u64;
                    if cancel.load(Ordering::Acquire)
                        || !published.lock().unwrap().is_active(job.stamp.generation)
                    {
                        counters.lock().unwrap().cancelled_runs += 1;
                        return None;
                    }
                    match outcome {
                        Ok(tokens) => {
                            let mut stats = counters.lock().unwrap();
                            *stats
                                .per_language_highlight_calls
                                .entry(lang.clone())
                                .or_insert(0) += 1;
                            stats
                                .per_language_last_highlight_us
                                .insert(lang.clone(), hl_us);
                            Some(Highlight {
                                stamp: job.stamp,
                                language: lang,
                                tokens,
                                line_starts: line_starts(&job.text),
                            })
                        }
                        Err(auto_ape::Error::Cancelled) => {
                            counters.lock().unwrap().cancelled_runs += 1;
                            None
                        }
                        Err(auto_ape::Error::Budget(kind)) => {
                            let mut stats = counters.lock().unwrap();
                            stats.budget_rejections += 1;
                            stats.last_error = Some(format!("ape.budget: {kind}"));
                            None
                        }
                        Err(error) => {
                            counters.lock().unwrap().last_error = Some(error.to_string());
                            eprintln!("{error}");
                            None
                        }
                    }
                });
                let _ = reply.send(result);
            }
            JobKind::Outline(reply) => {
                let result = provider.as_ref().and_then(|provider| {
                    match provider.outline(&job.text) {
                        Ok(items) => {
                            let mut stats = counters.lock().unwrap();
                            *stats
                                .per_language_highlight_calls
                                .entry(lang.clone())
                                .or_insert(0) += 1;
                            Some(Outline {
                                stamp: job.stamp,
                                language: lang,
                                items,
                            })
                        }
                        Err(error) => {
                            counters.lock().unwrap().last_error = Some(error.to_string());
                            eprintln!("{error}");
                            None
                        }
                    }
                });
                let _ = reply.send(result);
            }
        }
    }
}

impl CodeEditorCore {
    pub(crate) fn ape_redraw_interval(&self) -> Option<Duration> {
        host()?;
        suffix(&self.config().lang).map(|_| POLL_INTERVAL)
    }

    fn current_ape_route_for(&self, point: &str, suffix: &str) -> Option<(Package, Stamp)> {
        let catalog = host()?.catalog.lock().unwrap();
        let (package, contrib, generation) = catalog.select_contribution(point, suffix).ok()??;
        Some((
            package.projected(&contrib),
            Stamp {
                generation,
                revision: self.revision(),
            },
        ))
    }

    fn current_ape_route(&self, suffix: &str) -> Option<(Package, Stamp)> {
        self.current_ape_route_for(SYNTAX_POINT, suffix)
    }

    pub(super) fn ape_frame(&self, lang: &str) -> Option<Overlay> {
        let suffix = suffix(lang)?;
        let host = host()?;
        self.poll_ape_outline(suffix);
        let mut editor = self.ape.lock().unwrap();
        let Some((package, stamp)) = self.current_ape_route(suffix) else {
            *editor = EditorHighlight::default();
            return Some(Overlay(None));
        };
        editor.receive(&stamp);
        if editor.pending.is_none() && editor.completed.as_ref() != Some(&stamp) {
            let snapshot = self.doc_snapshot();
            if snapshot.len_bytes() > MAX_DOCUMENT_BYTES {
                editor.completed = Some(stamp.clone());
                editor.visible = None;
            } else {
                let (reply, receive) = mpsc::channel();
                let job = Job {
                    package,
                    stamp: stamp.clone(),
                    text: self.text(),
                    kind: JobKind::Syntax(reply),
                };
                if host.jobs.try_send(job).is_ok() {
                    editor.pending = Some((stamp.clone(), receive));
                }
            }
        }
        Some(Overlay(
            editor
                .visible
                .as_ref()
                .filter(|shown| shown.stamp == stamp)
                .cloned(),
        ))
    }

    pub(super) fn poll_ape_outline(&self, suffix: &str) -> Option<Arc<Outline>> {
        let host = host()?;
        let mut editor = self.ape_outline.lock().unwrap();
        let Some((package, stamp)) = self.current_ape_route_for(OUTLINE_POINT, suffix) else {
            *editor = EditorOutline::default();
            return None;
        };
        editor.receive(&stamp);
        if editor.pending.is_none() && editor.completed.as_ref() != Some(&stamp) {
            let snapshot = self.doc_snapshot();
            if snapshot.len_bytes() > MAX_DOCUMENT_BYTES {
                editor.completed = Some(stamp.clone());
                editor.visible = None;
            } else {
                let (reply, receive) = mpsc::channel();
                let job = Job {
                    package,
                    stamp: stamp.clone(),
                    text: self.text(),
                    kind: JobKind::Outline(reply),
                };
                if host.jobs.try_send(job).is_ok() {
                    editor.pending = Some((stamp.clone(), receive));
                }
            }
        }
        editor
            .visible
            .as_ref()
            .filter(|shown| shown.stamp == stamp)
            .cloned()
    }

    pub(crate) fn ape_outline_json(&self) -> String {
        let config = self.config();
        let Some(suffix) = suffix(&config.lang) else {
            return "[]".to_string();
        };
        match self.poll_ape_outline(suffix) {
            Some(outline) => {
                serde_json::to_string(&outline.items).unwrap_or_else(|_| "[]".to_string())
            }
            None => "[]".to_string(),
        }
    }

    pub(crate) fn ape_diagnostics_json(&self) -> String {
        self.ape_diagnostics.lock().unwrap().to_json()
    }

    pub(crate) fn set_ape_diagnostics(
        &self,
        generation: u64,
        items: Vec<DiagnosticItem>,
    ) -> Result<(), auto_ape::Error> {
        let text = self.edit_baseline();
        let rev = self.revision();
        self.ape_diagnostics
            .lock()
            .unwrap()
            .set(generation, rev, &text, items)
    }

    pub(crate) fn apply_ape_action(
        &self,
        granted: &BTreeSet<String>,
        batch: &ActionEditBatch,
        font_system: &mut FontSystem,
    ) -> Result<(), auto_ape::Error> {
        apply_action_batch_to_editor(self, granted, batch, font_system)
    }

    pub(crate) fn ape_probe(&self) -> serde_json::Value {
        let overlay = self.ape.lock().unwrap();
        let visible = overlay.visible.clone();
        drop(overlay);
        let outline_slot = self.ape_outline.lock().unwrap();
        let outline_visible = outline_slot.visible.clone();
        drop(outline_slot);
        let visible = visible.as_ref();
        let outline_visible = outline_visible.as_ref();
        let host_ref = host();
        let host_id = host_ref.and_then(|h| h.host_id.clone());
        let (catalog, policy_version) = match host_ref {
            Some(host) => {
                let cat = host.catalog.lock().unwrap();
                (Some(cat.revision()), Some(cat.policy_version()))
            }
            None => (None, None),
        };
        let stats = host_ref.map(|host| serde_json::to_value(&*host.stats.lock().unwrap()).unwrap());
        let (cursor_line, cursor_col, selected_bytes) = self.cursor_info();
        serde_json::json!({
            "host": host_id,
            "catalog": catalog,
            "policy_version": policy_version,
            "generation": visible.map(|value| value.stamp.generation),
            "language": visible.map(|value| value.language.as_str()),
            "outline_generation": outline_visible.map(|value| value.stamp.generation),
            "outline_language": outline_visible.map(|value| value.language.as_str()),
            "outline": outline_visible.map(|value| &value.items),
            "cursor_line": cursor_line,
            "cursor_col": cursor_col,
            "revision": self.revision(),
            "selected": Self::selection_text_exact(&*self.editor_lock()).map(|t| t.chars().count()).unwrap_or(0),
            "selected_bytes": selected_bytes,
            "text": if self.doc_snapshot().len_bytes() <= 4096 { Some(self.text()) } else { None },
            "tokens": visible.map(|value| &value.tokens),
            "stats": stats
        })
    }
}

pub(super) struct Overlay(Option<Arc<Highlight>>);

impl Overlay {
    pub(super) fn attrs(&self, line: usize, len: usize, theme: &CodeEditorTheme) -> AttrsList {
        let attrs = Attrs::new();
        let mut result = AttrsList::new(&attrs);
        let Some(highlight) = self.0.as_ref() else {
            return result;
        };
        let Some(&first) = highlight.line_starts.get(line) else {
            return result;
        };
        let last = first + len;
        let start = highlight.tokens.partition_point(|token| token.end <= first);
        for token in highlight.tokens[start..]
            .iter()
            .take_while(|token| token.start < last)
        {
            let color = match token.category {
                Category::Keyword => theme.syntax.keyword,
                Category::Constant => theme.syntax.constant,
                Category::Number => theme.syntax.number,
                Category::String => theme.syntax.string,
                Category::Comment => theme.syntax.comment,
                Category::Function => theme.syntax.function,
                Category::Type => theme.syntax.type_,
                Category::Variable => theme.syntax.variable,
                Category::Punctuation => theme.syntax.punctuation,
            };
            let Rgba { r, g, b, a } = color;
            let channel = |value: f32| (value * 255.0).round() as u8;
            let color = Color::rgba(channel(r), channel(g), channel(b), channel(a));
            result.add_span(
                (token.start.max(first) - first)..(token.end.min(last) - first),
                &attrs.clone().color(color),
            );
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_coordinates_follow_editor_line_endings() {
        let text = "é = true\rβ = true\r\ntrue";
        let rules = br#"[{"word":"true","category":"constant"}]"#;
        let provider = Provider::prepare(Payload::Resource, rules).unwrap();
        let tokens = provider.highlight(text).unwrap();
        let highlight = Highlight {
            stamp: Stamp {
                generation: 1,
                revision: 1,
            },
            language: "toml".into(),
            line_starts: line_starts(text),
            tokens,
        };
        let overlay = Overlay(Some(Arc::new(highlight)));
        let theme = crate::ui::code_editor::theme::current_theme();
        for (row, width, span) in [(0, 9, 5..9), (1, 9, 5..9), (2, 4, 0..4)] {
            let attrs = overlay.attrs(row, width, &theme);
            let spans: Vec<_> = attrs.spans_iter().map(|(range, _)| range.clone()).collect();
            assert_eq!(spans, [span], "row {row} of mixed line endings");
        }
    }

    #[test]
    fn queued_documents_share_one_prepared_provider() {
        use std::fs;
        let directory = tempfile::tempdir().unwrap();
        let declaration = directory.path().join("plugin.at");
        let resource = directory.path().join("syntax.json");
        let distribution = directory.path().join("package");
        fs::write(
            &declaration,
            r#"{
            schema: "ape.plugin/v1"
            id: "toml"
            version: "1"
            language: "toml"
            suffix: ".toml"
            point: "editor.syntax/v1"
            payload: "resource"
        }"#,
        )
        .unwrap();
        fs::write(&resource, br#"[{"word":"true","category":"constant"}]"#).unwrap();
        auto_ape::store::pack(&declaration, &resource, &distribution).unwrap();
        let store = PackageStore::new(directory.path().join("installed"));
        let catalog = store
            .apply(0, auto_ape::Command::Install(&distribution))
            .unwrap();
        let (package, generation) = catalog.select(".toml").unwrap().unwrap();
        let (send, queue) = mpsc::sync_channel(2);
        let mut replies = Vec::new();
        for text in ["true", "é = true"] {
            let (reply, result) = mpsc::channel();
            send.send(Job {
                package: package.clone(),
                stamp: Stamp {
                    generation,
                    revision: 1,
                },
                text: text.into(),
                kind: JobKind::Syntax(reply),
            })
            .unwrap();
            replies.push(result);
        }
        drop(send);
        let counters = Mutex::new(Stats::default());
        serve(store, &Mutex::new(Catalog::default()), &counters, queue);
        for (result, start) in replies.into_iter().zip([0, 5]) {
            assert_eq!(
                result.recv().unwrap().unwrap().tokens,
                [Token {
                    start,
                    end: start + 4,
                    category: Category::Constant
                }]
            );
        }
        let counters = counters.into_inner().unwrap();
        assert_eq!((counters.payload_reads, counters.activations), (1, 1));
    }

    #[test]
    fn stale_worker_replies_cannot_become_visible_after_update_or_edit() {
        let current = Stamp {
            generation: 3,
            revision: 5,
        };
        let mut editor = EditorHighlight::default();
        for (generation, revision, accepted) in [(1, 5, false), (3, 4, false), (3, 5, true)] {
            let stamp = Stamp {
                generation,
                revision,
            };
            let (sender, reply) = mpsc::channel();
            sender
                .send(Some(Highlight {
                    stamp: stamp.clone(),
                    language: "toml".into(),
                    tokens: vec![],
                    line_starts: vec![0],
                }))
                .unwrap();
            editor.pending = Some((stamp, reply));
            editor.receive(&current);
            assert_eq!(editor.visible.is_some(), accepted);
            assert!(editor.pending.is_none());
        }
        let (sender, reply) = mpsc::channel();
        editor.pending = Some((current, reply));
        editor.discard_retired(&Catalog::default());
        assert!(editor.completed.is_none() && editor.visible.is_none());
        assert!(
            sender.send(None).is_err(),
            "retired replies have no receiver"
        );
    }

    #[cfg(feature = "highlight-treesitter")]
    #[test]
    fn json_and_python_query_packs_match_static_baseline_and_reclaim_on_uninstall() {
        use std::fs;

        let dir = tempfile::tempdir().unwrap();
        let store = PackageStore::new(dir.path().join("installed"));

        let pack_ts = |name: &str, id: &str, ver: &str, lang: &str, suffix: &str, parser: &str, abi: u32, query: &str| {
            let decl = dir.path().join(format!("{name}.at"));
            let scm = dir.path().join(format!("{name}.scm"));
            let out = dir.path().join(name);
            fs::write(
                &decl,
                format!(
                    r#"{{
                        schema: "ape.plugin/v1"
                        id: "{id}"
                        version: "{ver}"
                        point: "editor.syntax/v1"
                        language: "{lang}"
                        suffix: "{suffix}"
                        payload: "treesitter_query"
                        parser: "{parser}"
                        parser_abi: {abi}
                    }}"#
                ),
            )
            .unwrap();
            fs::write(&scm, query).unwrap();
            auto_ape::store::pack(&decl, &scm, &out).unwrap();
            out
        };

        let (_, json_abi) = super::super::treesitter::builtin_parser("json").unwrap();
        let (_, py_abi) = super::super::treesitter::builtin_parser("python").unwrap();

        let json_v1 = pack_ts(
            "json_v1",
            "autoedit.json",
            "1.0.0",
            "json",
            ".json",
            "json",
            json_abi,
            tree_sitter_json::HIGHLIGHTS_QUERY,
        );
        let py_v1 = pack_ts(
            "py_v1",
            "autoedit.python",
            "1.0.0",
            "python",
            ".py",
            "python",
            py_abi,
            tree_sitter_python::HIGHLIGHTS_QUERY,
        );

        let bad_parser = pack_ts(
            "bad_parser",
            "autoedit.bad",
            "1.0.0",
            "json",
            ".bad",
            "nonexistent_parser",
            14,
            "(string) @string\n",
        );
        assert!(matches!(
            store.apply_with(0, Command::Install(&bad_parser), admit_package),
            Err(auto_ape::Error::Compatibility(_))
        ));
        let bad_abi = pack_ts(
            "bad_abi",
            "autoedit.badabi",
            "1.0.0",
            "json",
            ".bad",
            "json",
            json_abi + 99,
            "(string) @string\n",
        );
        assert!(matches!(
            store.apply_with(0, Command::Install(&bad_abi), admit_package),
            Err(auto_ape::Error::Compatibility(_))
        ));
        let bad_query = pack_ts(
            "bad_query",
            "autoedit.badq",
            "1.0.0",
            "json",
            ".bad",
            "json",
            json_abi,
            "(no_such_node_xyz) @keyword\n",
        );
        assert!(matches!(
            store.apply_with(0, Command::Install(&bad_query), admit_package),
            Err(auto_ape::Error::Resource(_))
        ));
        assert_eq!(store.catalog().unwrap().revision(), 0);

        store
            .apply_with(0, Command::Install(&json_v1), admit_package)
            .unwrap();
        store
            .apply_with(1, Command::Install(&py_v1), admit_package)
            .unwrap();

        let catalog = store.catalog().unwrap();
        let (json_pkg, json_gen) = catalog.select(".json").unwrap().unwrap();
        let json_bytes = store.read_payload(json_pkg).unwrap();
        let json_provider = ActiveProvider::prepare(json_pkg, &json_bytes).unwrap();
        for sample in [
            r#"{"键": "值", "ok": true, "n": 42}"#,
            r#"{"broken": [1, 2, }"#,
            r#" {"键": "值", "ok": true, "n": 42}"#,
        ] {
            let ape_tokens = json_provider.highlight(sample).unwrap();
            let static_tokens =
                super::super::treesitter::static_baseline_tokens("json", sample).unwrap();
            assert_eq!(ape_tokens, static_tokens, "json parity on {sample}");
        }

        let (py_pkg, _) = catalog.select(".py").unwrap().unwrap();
        let py_bytes = store.read_payload(py_pkg).unwrap();
        let py_provider = ActiveProvider::prepare(py_pkg, &py_bytes).unwrap();
        for sample in [
            "# 注释\ndef 函(x):\n    return \"文\" if x else None\n",
            "def broken(:\n    return 1\n",
            " # 注释\ndef 函(x):\n    return \"文\" if x else None\n",
        ] {
            let ape_tokens = py_provider.highlight(sample).unwrap();
            let static_tokens =
                super::super::treesitter::static_baseline_tokens("python", sample).unwrap();
            assert_eq!(ape_tokens, static_tokens, "python parity on {sample}");
        }

        // Lazy worker execution: two JSON docs share one preparation; Python reads stay 0.
        let (send, queue) = mpsc::sync_channel(2);
        let mut replies = Vec::new();
        for text in [r#"{"a": 1}"#, r#"{"b": true}"#] {
            let (reply, rx) = mpsc::channel();
            send.send(Job {
                package: json_pkg.clone(),
                stamp: Stamp {
                    generation: json_gen,
                    revision: 1,
                },
                text: text.into(),
                kind: JobKind::Syntax(reply),
            })
            .unwrap();
            replies.push(rx);
        }
        drop(send);
        let counters = Mutex::new(Stats::default());
        serve(store.clone(), &Mutex::new(Catalog::default()), &counters, queue);
        for rx in replies {
            assert!(rx.recv().unwrap().is_some());
        }
        let stats = counters.into_inner().unwrap();
        assert_eq!(stats.per_language_reads.get("json").copied(), Some(1));
        assert_eq!(stats.per_language_activations.get("json").copied(), Some(1));
        assert_eq!(stats.per_language_reads.get("python").copied(), None);

        // Uninstall both and verify live_providers drops to 0.
        store
            .apply_with(2, Command::Uninstall("autoedit.json"), admit_package)
            .unwrap();
        store
            .apply_with(3, Command::Uninstall("autoedit.python"), admit_package)
            .unwrap();
        assert_eq!(store.catalog().unwrap().revision(), 4);
    }

    #[test]
    fn outline_validation_host_isolation_and_late_revision_rejection() {
        let dir = tempfile::tempdir().unwrap();
        let pack_result = |name: &str, id: &str, version: &str, point: &str, host: Option<&str>| {
            let decl = dir.path().join(format!("{name}.at"));
            let host_line = host
                .map(|h| format!("host: \"{h}\"\n  "))
                .unwrap_or_default();
            std::fs::write(
                &decl,
                format!(
                    "{{\n  schema: \"ape.plugin/v1\"\n  id: \"{id}\"\n  version: \"{version}\"\n  point: \"{point}\"\n  {host_line}language: \"markdown\"\n  suffix: \".md\"\n  payload: \"resource\"\n}}\n"
                ),
            )
            .unwrap();
            let rules = dir.path().join(format!("{name}.json"));
            std::fs::write(
                &rules,
                r####"[{"prefix":"# ","level":1},{"prefix":"## ","level":2},{"prefix":"### ","level":3}]"####,
            )
            .unwrap();
            let pkg = dir.path().join(format!("{name}-pkg"));
            auto_ape::store::pack(&decl, &rules, &pkg).map(|()| pkg)
        };

        let root = dir.path().join("ape-root");
        let root_str = root.to_string_lossy().to_string();
        let md_v1 = pack_result("md_v1", "ape.outline.md", "0.1.0", OUTLINE_POINT, None).unwrap();
        assert!(matches!(
            pack_result(
                "bad_major",
                "ape.outline.v2",
                "0.1.0",
                "editor.outline/v2",
                None,
            ),
            Err(auto_ape::Error::Compatibility(_))
        ));
        // Valid syntax package packed for autoedit, but rejected by autodown (which only supports outline/v1).
        let syntax_decl = dir.path().join("syntax_only.at");
        std::fs::write(
            &syntax_decl,
            "{\n  schema: \"ape.plugin/v1\"\n  id: \"ape.syntax.only\"\n  version: \"0.1.0\"\n  point: \"editor.syntax/v1\"\n  language: \"markdown\"\n  suffix: \".md\"\n  payload: \"resource\"\n}\n",
        )
        .unwrap();
        let syntax_rules = dir.path().join("syntax_only.json");
        std::fs::write(&syntax_rules, r#"[{"word":"true","category":"constant"}]"#).unwrap();
        let syntax_pkg = dir.path().join("syntax_only-pkg");
        auto_ape::store::pack(&syntax_decl, &syntax_rules, &syntax_pkg).unwrap();

        let autoedit_only = pack_result(
            "ae_only",
            "autoedit.only.md",
            "0.1.0",
            OUTLINE_POINT,
            Some("autoedit"),
        )
        .unwrap();

        // Install into autoedit; reject unsupported point and wrong-host on autodown.
        let rev = manage_catalog_cli(&[
            "--host".into(),
            "autoedit".into(),
            "install".into(),
            root_str.clone(),
            md_v1.to_string_lossy().into(),
        ])
        .unwrap();
        assert_eq!(rev, "1");
        assert!(matches!(
            manage_catalog_cli(&[
                "--host".into(),
                "autodown".into(),
                "install".into(),
                root_str.clone(),
                syntax_pkg.to_string_lossy().into(),
            ]),
            Err(auto_ape::Error::Compatibility(_))
        ));
        assert!(matches!(
            manage_catalog_cli(&[
                "--host".into(),
                "autodown".into(),
                "install".into(),
                root_str.clone(),
                autoedit_only.to_string_lossy().into(),
            ]),
            Err(auto_ape::Error::Compatibility(_))
        ));

        // Install shared package into autodown, then revoke it; autoedit stays authorized.
        manage_catalog_cli(&[
            "--host".into(),
            "autodown".into(),
            "install".into(),
            root_str.clone(),
            md_v1.to_string_lossy().into(),
        ])
        .unwrap();
        manage_catalog_cli(&[
            "--host".into(),
            "autodown".into(),
            "revoke".into(),
            root_str.clone(),
            "ape.outline.md".into(),
        ])
        .unwrap();

        let ad_store = PackageStore::for_host(&root, "autodown").unwrap();
        let ae_store = PackageStore::for_host(&root, "autoedit").unwrap();
        let ad_cat = ad_store.catalog().unwrap();
        assert!(matches!(
            ad_cat.select_for_point(OUTLINE_POINT, ".md"),
            Err(auto_ape::Error::Permission(_))
        ));
        let ae_cat = ae_store.catalog().unwrap();
        let (ae_pkg, _) = ae_cat
            .select_for_point(OUTLINE_POINT, ".md")
            .unwrap()
            .unwrap();
        let bytes = ae_store.read_payload(ae_pkg).unwrap();
        let provider = ActiveProvider::prepare(ae_pkg, &bytes).unwrap();
        let text = "# 章节一\n正文\n## 二级标题\n";
        let items = provider.outline(text).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].level, 1);
        assert_eq!(items[0].title, "章节一");
        assert_eq!(items[0].start, 0);
        assert_eq!(items[1].level, 2);
        assert_eq!(items[1].title, "二级标题");
        assert_eq!(items[1].start, "# 章节一\n正文\n".len());

        // Late-revision rejection: reply for revision 1 is dropped when current stamp is revision 2.
        let mut slot = EditorOutline::default();
        let (tx, rx) = mpsc::channel();
        slot.pending = Some((
            Stamp {
                generation: 1,
                revision: 1,
            },
            rx,
        ));
        tx.send(Some(Outline {
            stamp: Stamp {
                generation: 1,
                revision: 1,
            },
            language: "markdown".into(),
            items,
        }))
        .unwrap();
        slot.receive(&Stamp {
            generation: 1,
            revision: 2,
        });
        assert!(slot.visible.is_none());
        assert!(slot.completed.is_none());
    }

    #[cfg(feature = "ape-av")]
    #[test]
    fn revocation_cancels_inflight_and_releases_provider() {
        let dir = tempfile::tempdir().unwrap();
        let key = auto_ape::KeyPairFile::generate("k1").unwrap();
        let abc = auto_ape::av::compile_abc(
            br#"fn main(q str) []int {
    if q == "ok\n" {
        return [0, 2, 2]
    }
    return List<int>.new()
}
"#,
        )
        .unwrap();
        let decl = dir.path().join("plugin.at");
        let payload = dir.path().join("hl.abc");
        let pkg = dir.path().join("pkg");
        std::fs::write(
            &decl,
            "{\n  schema: \"ape.plugin/v1\"\n  id: \"third.abc\"\n  version: \"1.0.0\"\n  point: \"editor.syntax/v1\"\n  language: \"toml\"\n  suffix: \".toml\"\n  payload: \"abc\"\n  permissions: [\"code.abc\"]\n}\n",
        )
        .unwrap();
        std::fs::write(&payload, &abc).unwrap();
        auto_ape::store::pack(&decl, &payload, &pkg).unwrap();
        auto_ape::store::sign_package_dir(&key, "acme.dev", &pkg).unwrap();

        let store = PackageStore::new(dir.path().join("store"));
        store
            .update_trust(|cfg| {
                cfg.require_signed = true;
                cfg.add_publisher_key("acme.dev", "k1", &key.public_key_hex)
            })
            .unwrap();
        let cat = store
            .apply_with(0, Command::Install(&pkg), admit_package)
            .unwrap();
        let (installed, gen) = cat.select(".toml").unwrap().unwrap();

        let published = Arc::new(Mutex::new(cat.clone()));
        let cancel_flags = Arc::new(Mutex::new(HashMap::new()));
        let counters = Arc::new(Mutex::new(Stats::default()));
        let (send, queue) = mpsc::sync_channel(4);

        let pub_clone = published.clone();
        let flags_clone = cancel_flags.clone();
        let stats_clone = counters.clone();
        let store_clone = store.clone();
        let handle = std::thread::spawn(move || {
            serve_with_cancel(store_clone, &pub_clone, &stats_clone, &flags_clone, queue);
        });

        let (tx1, rx1) = mpsc::channel();
        send.send(Job {
            package: installed.clone(),
            stamp: Stamp {
                generation: gen,
                revision: 1,
            },
            text: "ok\n".into(),
            kind: JobKind::Syntax(tx1),
        })
        .unwrap();
        assert!(rx1.recv().unwrap().is_some());

        // Revoke publisher -> publish_catalog_update marks gen cancelled -> subsequent job is rejected.
        let (_, revoked_cat) = store
            .update_trust(|cfg| {
                cfg.revoke_publisher("acme.dev");
                Ok(())
            })
            .unwrap();
        publish_catalog_update(&revoked_cat, &published, &cancel_flags);
        std::thread::sleep(POLL_INTERVAL + Duration::from_millis(20));

        let (tx2, rx2) = mpsc::channel();
        send.send(Job {
            package: installed.clone(),
            stamp: Stamp {
                generation: gen,
                revision: 2,
            },
            text: "ok\n".into(),
            kind: JobKind::Syntax(tx2),
        })
        .unwrap();
        assert!(rx2.recv().unwrap().is_none());
        drop(send);
        handle.join().unwrap();

        let stats = counters.lock().unwrap();
        assert_eq!(stats.live_providers, 0);
        assert!(stats.dropped_providers >= 1);
    }

    #[test]
    fn v2_multi_contribution_apepkg_serves_syntax_and_outline_together() {
        let dir = tempfile::tempdir().unwrap();
        let src_root = dir.path().join("src");
        std::fs::create_dir_all(src_root.join("syntax")).unwrap();
        std::fs::create_dir_all(src_root.join("outline")).unwrap();
        std::fs::write(
            src_root.join("syntax/md.json"),
            br#"[{"word":"true","category":"constant"}]"#,
        )
        .unwrap();
        std::fs::write(
            src_root.join("outline/md.json"),
            br##"[{"prefix":"# ","level":1,"strip_prefix":true}]"##,
        )
        .unwrap();
        let decl = dir.path().join("pkg.at");
        std::fs::write(
            &decl,
            r####"{
  schema: "ape.plugin/v2"
  id: "acme.md_bundle"
  version: "1.0.0"
  host: "autoedit"
  contributes: [
    { id: "syn", point: "editor.syntax/v1", language: "markdown", suffixes: [".md"], payload: "resource", file: "syntax/md.json" },
    { id: "out", point: "editor.outline/v1", language: "markdown", suffixes: [".md"], payload: "resource", file: "outline/md.json" }
  ]
}
"####,
        )
        .unwrap();
        let apkg = dir.path().join("acme.md_bundle.apepkg");
        auto_ape::store::pack_apepkg(&decl, &src_root, &apkg).unwrap();

        let store = PackageStore::for_host(dir.path().join("store"), "autoedit").unwrap();
        let cat = store
            .apply_with(0, Command::Install(&apkg), admit_package)
            .unwrap();
        let (pkg_s, c_s, gen_s) = cat
            .select_contribution(SYNTAX_POINT, ".md")
            .unwrap()
            .unwrap();
        let (pkg_o, c_o, gen_o) = cat
            .select_contribution(OUTLINE_POINT, ".md")
            .unwrap()
            .unwrap();
        assert_eq!(gen_s, gen_o);

        let published = Arc::new(Mutex::new(cat.clone()));
        let counters = Arc::new(Mutex::new(Stats::default()));
        let flags = Arc::new(Mutex::new(HashMap::new()));
        let (send, recv) = mpsc::channel();
        let store_clone = store.clone();
        let pub_clone = Arc::clone(&published);
        let stats_clone = Arc::clone(&counters);
        let flags_clone = Arc::clone(&flags);
        let handle = std::thread::spawn(move || {
            serve_with_cancel(store_clone, &pub_clone, &stats_clone, &flags_clone, recv);
        });

        let (tx_s, rx_s) = mpsc::channel();
        send.send(Job {
            package: pkg_s.projected(&c_s),
            stamp: Stamp {
                generation: gen_s,
                revision: 1,
            },
            text: "# Title\ntrue\n".into(),
            kind: JobKind::Syntax(tx_s),
        })
        .unwrap();
        let (tx_o, rx_o) = mpsc::channel();
        send.send(Job {
            package: pkg_o.projected(&c_o),
            stamp: Stamp {
                generation: gen_o,
                revision: 1,
            },
            text: "# Title\ntrue\n".into(),
            kind: JobKind::Outline(tx_o),
        })
        .unwrap();

        assert_eq!(rx_s.recv().unwrap().unwrap().tokens.len(), 1);
        assert_eq!(rx_o.recv().unwrap().unwrap().items.len(), 1);

        let uninst = store
            .apply_with(cat.revision(), Command::Uninstall("acme.md_bundle"), admit_package)
            .unwrap();
        publish_catalog_update(&uninst, &published, &flags);
        std::thread::sleep(POLL_INTERVAL + Duration::from_millis(20));
        drop(send);
        handle.join().unwrap();

        let stats = counters.lock().unwrap();
        assert_eq!(stats.live_providers, 0);
        assert_eq!(stats.dropped_providers, 2);
    }

    #[test]
    fn host_abi_v2_command_registration_diagnostics_and_atomic_undoable_edits() {
        use super::super::CodeEditorConfig;
        use auto_ape::{DiagnosticSeverity, TextEdit};

        let dir = tempfile::tempdir().unwrap();
        let src_dir = dir.path().join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::write(
            src_dir.join("commands.json"),
            r#"[{"id":"acme.tidy","title":"Tidy Code","keybinding":"Ctrl+Alt+L"}]"#,
        )
        .unwrap();
        let decl = dir.path().join("plugin.at");
        std::fs::write(
            &decl,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.tidy_pkg"
  version: "1.0.0"
  host: "autoedit"
  permissions: ["editor.read", "editor.edit"]
  activation_events: ["on_command:acme.tidy"]
  contributes: [
    { id: "cmd", point: "editor.command/v1", language: "auto", suffixes: [".at"], payload: "resource", file: "commands.json" }
  ]
}
"#,
        )
        .unwrap();
        let apkg = dir.path().join("acme.tidy.apepkg");
        auto_ape::store::pack_apepkg(&decl, &src_dir, &apkg).unwrap();

        let store = PackageStore::for_host(dir.path().join("store"), "autoedit").unwrap();
        let cat = store
            .apply_with(0, Command::Install(&apkg), admit_package)
            .unwrap();
        let cmds = registered_commands(&cat, &store);
        assert_eq!(cmds.len(), 1);
        assert_eq!(cmds[0].id, "acme.tidy");

        let mut fs = FontSystem::new();
        let core = CodeEditorCore::new("ape-abi-v2-test", CodeEditorConfig::default(), &mut fs);
        core.set_text("fn main() {\n  let x = 1\n}\n", &mut fs);
        let initial_rev = core.revision();

        core.set_ape_diagnostics(
            1,
            vec![DiagnosticItem {
                start: 14,
                end: 23,
                severity: DiagnosticSeverity::Warning,
                code: Some("W001".into()),
                message: "unused x".into(),
            }],
        )
        .unwrap();
        assert!(core.ape_diagnostics_json().contains("unused x"));

        let no_edit_perms: BTreeSet<String> = ["editor.read".to_string()].into_iter().collect();
        let batch = ActionEditBatch {
            base_revision: initial_rev,
            edits: vec![
                TextEdit {
                    start: 3,
                    end: 7,
                    new_text: "entry".into(),
                },
                TextEdit {
                    start: 18,
                    end: 19,
                    new_text: "y".into(),
                },
            ],
        };
        assert!(matches!(
            core.apply_ape_action(&no_edit_perms, &batch, &mut fs),
            Err(auto_ape::Error::Permission(_))
        ));
        assert_eq!(core.text(), "fn main() {\n  let x = 1\n}\n");

        let granted = cat.granted_permissions("acme.tidy_pkg").unwrap();
        let stale_batch = ActionEditBatch {
            base_revision: initial_rev + 99,
            edits: batch.edits.clone(),
        };
        assert!(matches!(
            core.apply_ape_action(granted, &stale_batch, &mut fs),
            Err(auto_ape::Error::Conflict(_))
        ));
        assert_eq!(core.text(), "fn main() {\n  let x = 1\n}\n");

        core.apply_ape_action(granted, &batch, &mut fs).unwrap();
        assert_eq!(core.text(), "fn entry() {\n  let y = 1\n}\n");
        assert_eq!(core.ape_diagnostics_json(), "[]");

        core.do_undo();
        assert_eq!(core.text(), "fn main() {\n  let x = 1\n}\n");
    }

    #[cfg(feature = "ape-av")]
    #[test]
    fn resident_hotswap_preserves_editor_buffer_undo_and_isolates_faults() {
        use super::super::CodeEditorConfig;
        use auto_ape::resident::{
            compile_resident_units, link_resident_snapshot, ResidentPluginSession, ResidentState,
        };
        use auto_ape::TextEdit;

        let mut fs = FontSystem::new();
        let core = CodeEditorCore::new("ape-resident-test", CodeEditorConfig::default(), &mut fs);
        core.set_text("hello world\n", &mut fs);
        let perms: BTreeSet<String> = [CAP_EDITOR_EDIT.to_string()].into_iter().collect();
        core.apply_ape_action(
            &perms,
            &ActionEditBatch {
                base_revision: core.revision(),
                edits: vec![TextEdit {
                    start: 0,
                    end: 5,
                    new_text: "hi".into(),
                }],
            },
            &mut fs,
        )
        .unwrap();
        assert_eq!(core.text(), "hi world\n");

        let v1_src = r#"fn step(acc int) int {
    return acc + 1
}

fn loop_step(i int, n int, acc int) int {
    if i >= n {
        return acc
    }
    return loop_step(i + 1, n, step(acc))
}

fn main() int {
    return loop_step(0, 10, 0)
}
"#;
        let v2_src = r#"fn step(acc int) int {
    return acc + 10
}

fn loop_step(i int, n int, acc int) int {
    if i >= n {
        return acc
    }
    return loop_step(i + 1, n, step(acc))
}

fn main() int {
    return loop_step(0, 10, 0)
}
"#;
        let inf_src = r#"fn spin(x int) int {
    return spin(x + 1)
}

fn main() int {
    return spin(0)
}
"#;
        let snap1 =
            link_resident_snapshot(&compile_resident_units(v1_src, "d_main").unwrap(), "d_main", 1)
                .unwrap();
        let snap2 =
            link_resident_snapshot(&compile_resident_units(v2_src, "d_main").unwrap(), "d_main", 2)
                .unwrap();
        let inf_snap =
            link_resident_snapshot(&compile_resident_units(inf_src, "d_main").unwrap(), "d_main", 1)
                .unwrap();

        let mut good = ResidentPluginSession::start_bounded("acme.good", snap1, 200_000, 15);
        let mut bad = ResidentPluginSession::start_bounded("acme.bad", inf_snap, 200, 40);

        assert_eq!(good.step_slice().state, ResidentState::Running);
        while bad.metrics().state == ResidentState::Running {
            bad.step_slice();
        }
        assert_eq!(bad.metrics().state, ResidentState::Faulted);

        let swap = good.hotswap_at_safepoint(snap2).unwrap();
        assert!(swap.reached_boundary);
        while good.metrics().state == ResidentState::Running {
            good.step_slice();
        }
        assert_eq!(good.metrics().state, ResidentState::Finished);
        let val = good.outcome_i32().unwrap();
        assert!(val > 10 && val <= 100);
        good.release_retired_generations();
        assert_eq!(swap.retired_weak.strong_count(), 0);

        let metrics_json = serde_json::to_string(&good.metrics()).unwrap();
        assert!(metrics_json.contains("\"generation\":2"));

        // Editor buffer and single-step undo remain completely intact across fault & hot-swap.
        assert_eq!(core.text(), "hi world\n");
        core.do_undo();
        assert_eq!(core.text(), "hello world\n");
    }

    #[test]
    fn autoui_panel_status_settings_theme_cascade_and_uninstall_teardown() {
        let dir = tempfile::tempdir().unwrap();
        let src_dir = dir.path().join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::write(
            src_dir.join("panel.json"),
            r#"{"id":"acme.panel","title":"Inspector","location":"right","view":{"kind":"column","children":[{"kind":"text","value":"Ready"},{"kind":"badge","label":"v1"}]}}"#,
        )
        .unwrap();
        std::fs::write(
            src_dir.join("status.json"),
            r#"{"id":"acme.status","text":"APE","alignment":"right","priority":5}"#,
        )
        .unwrap();
        std::fs::write(src_dir.join("settings_ui.json"), "{}").unwrap();

        let decl = dir.path().join("plugin.at");
        std::fs::write(
            &decl,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.ui_pkg"
  version: "1.0.0"
  host: "autoedit"
  permissions: ["ui.render", "storage.plugin"]
  settings: {
    font_size: { kind: "int", default: 14, min: 10, max: 32 }
  }
  contributes: [
    { id: "panel", point: "ui.panel/v1", language: "auto", suffixes: [".at"], payload: "resource", file: "panel.json" },
    { id: "status", point: "ui.status/v1", language: "auto", suffixes: [".at"], payload: "resource", file: "status.json" },
    { id: "settings", point: "ui.settings/v1", language: "auto", suffixes: [".at"], payload: "resource", file: "settings_ui.json" }
  ]
}
"#,
        )
        .unwrap();
        let apkg = dir.path().join("acme.ui.apepkg");
        auto_ape::store::pack_apepkg(&decl, &src_dir, &apkg).unwrap();

        let store = PackageStore::for_host(dir.path().join("store"), "autoedit").unwrap();
        let cat = store
            .apply_with(0, Command::Install(&apkg), admit_package)
            .unwrap();

        let mut registry = ApeUiMountRegistry::default();
        registry.mount_from_catalog(&cat, &store).unwrap();
        assert_eq!(registry.panels.len(), 1);
        assert_eq!(registry.status_items.len(), 1);
        assert_eq!(registry.settings_forms["acme.ui_pkg"].len(), 1);

        registry.set_theme(ThemeProjection {
            dark: false,
            surface: "#ffffff".into(),
            foreground: "#111111".into(),
            accent: "#0066cc".into(),
        });
        assert!(registry.snapshot_json().contains("\"dark\":false"));

        // Persist setting & refresh form
        let storage = store.plugin_storage("acme.ui_pkg", &cat).unwrap();
        let pkg = cat.select_all_for_point(auto_ape::UI_SETTINGS_POINT).unwrap()[0].0;
        auto_ape::validate_and_persist_setting(
            "font_size",
            &pkg.settings()["font_size"],
            &serde_json::json!(18),
            &storage,
        )
        .unwrap();
        registry.mount_from_catalog(&cat, &store).unwrap();
        assert_eq!(
            registry.settings_forms["acme.ui_pkg"][0].value,
            serde_json::json!(18)
        );

        // Uninstall clears all mounted UI slots to zero
        let cat2 = store
            .apply_with(cat.revision(), Command::Uninstall("acme.ui_pkg"), admit_package)
            .unwrap();
        registry.mount_from_catalog(&cat2, &store).unwrap();
        assert_eq!(registry.panels.len(), 0);
        assert_eq!(registry.status_items.len(), 0);
        assert_eq!(registry.settings_forms.len(), 0);

        // Negative control: package without ui.render is rejected at mount time
        let bad_decl = dir.path().join("bad.at");
        std::fs::write(
            &bad_decl,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.no_render"
  version: "1.0.0"
  host: "autoedit"
  permissions: ["editor.read"]
  contributes: [
    { id: "panel", point: "ui.panel/v1", language: "auto", suffixes: [".at"], payload: "resource", file: "panel.json" }
  ]
}
"#,
        )
        .unwrap();
        let bad_apkg = dir.path().join("bad.apepkg");
        auto_ape::store::pack_apepkg(&bad_decl, &src_dir, &bad_apkg).unwrap();
        let cat3 = store
            .apply_with(cat2.revision(), Command::Install(&bad_apkg), admit_package)
            .unwrap();
        assert!(matches!(
            registry.mount_from_catalog(&cat3, &store),
            Err(auto_ape::Error::Permission(_))
        ));
    }

    #[test]
    fn language_intelligence_completion_hover_and_lsp_spec_admission() {
        use super::super::CodeEditorConfig;
        use auto_ape::{CompletionItem, HoverInfo, IntelligenceResponse, TextEdit};

        let dir = tempfile::tempdir().unwrap();
        let src_dir = dir.path().join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::write(src_dir.join("intelligence.json"), "{}").unwrap();
        std::fs::write(
            src_dir.join("lsp.json"),
            r#"{"id":"acme.lsp","language":"auto","command":"auto-lsp","args":["--stdio"]}"#,
        )
        .unwrap();
        let decl = dir.path().join("plugin.at");
        std::fs::write(
            &decl,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.lang_suite"
  version: "1.0.0"
  host: "autoedit"
  permissions: ["editor.read", "editor.edit", "process.lsp"]
  contributes: [
    { id: "intel", point: "language.intelligence/v1", language: "auto", suffixes: [".at"], payload: "resource", file: "intelligence.json" },
    { id: "lsp", point: "language.lsp/v1", language: "auto", suffixes: [".at"], payload: "resource", file: "lsp.json" }
  ]
}
"#,
        )
        .unwrap();
        let apkg = dir.path().join("suite.apepkg");
        auto_ape::store::pack_apepkg(&decl, &src_dir, &apkg).unwrap();

        let store = PackageStore::for_host(dir.path().join("store"), "autoedit").unwrap();
        let cat = store
            .apply_with(0, Command::Install(&apkg), admit_package)
            .unwrap();
        assert_eq!(
            cat.select_all_for_point(auto_ape::LANG_INTELLIGENCE_POINT)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            cat.select_all_for_point(auto_ape::LANG_LSP_POINT)
                .unwrap()
                .len(),
            1
        );

        let mut fs = FontSystem::new();
        let core = CodeEditorCore::new("ape-intel-test", CodeEditorConfig::default(), &mut fs);
        core.set_text("fn main() {\n  pri\n}\n", &mut fs);
        let rev = core.revision();
        let granted = cat.granted_permissions("acme.lang_suite").unwrap();

        let resp = IntelligenceResponse {
            base_revision: rev,
            completions: vec![CompletionItem {
                label: "println".into(),
                kind: "function".into(),
                detail: None,
                insert_text: "println()".into(),
                sort_text: None,
            }],
            hover: Some(HoverInfo {
                contents: "prints line".into(),
                start: Some(3),
                end: Some(7),
            }),
            edits: vec![TextEdit {
                start: 14,
                end: 17,
                new_text: "println()".into(),
            }],
        };

        // Stale revision rejected without mutating text
        let mut stale = resp.clone();
        stale.base_revision = rev + 1;
        assert!(matches!(
            apply_intelligence_response(&core, granted, &stale, &mut fs),
            Err(auto_ape::Error::Conflict(_))
        ));
        assert_eq!(core.text(), "fn main() {\n  pri\n}\n");

        let items = apply_intelligence_response(&core, granted, &resp, &mut fs).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(core.text(), "fn main() {\n  println()\n}\n");
        core.do_undo();
        assert_eq!(core.text(), "fn main() {\n  pri\n}\n");
    }

    #[test]
    fn marketplace_search_approval_sideload_and_monitor_disable_lifecycle() {
        let dir = tempfile::tempdir().unwrap();
        let src_dir = dir.path().join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::write(src_dir.join("rules.json"), r#"[{"word":"ok","category":"keyword"}]"#).unwrap();

        let decl_v1 = dir.path().join("v1.at");
        std::fs::write(
            &decl_v1,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.market_pkg"
  version: "1.0.0"
  host: "autoedit"
  permissions: ["editor.read"]
  contributes: [{ id: "syn", point: "editor.syntax/v1", language: "auto", suffixes: [".mkt"], payload: "resource", file: "rules.json" }]
}
"#,
        )
        .unwrap();
        let pkg_v1 = dir.path().join("v1.apepkg");
        auto_ape::store::pack_apepkg(&decl_v1, &src_dir, &pkg_v1).unwrap();

        let decl_v2 = dir.path().join("v2.at");
        std::fs::write(
            &decl_v2,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.market_pkg"
  version: "2.0.0"
  host: "autoedit"
  permissions: ["editor.read", "editor.edit"]
  contributes: [{ id: "syn", point: "editor.syntax/v1", language: "auto", suffixes: [".mkt"], payload: "resource", file: "rules.json" }]
}
"#,
        )
        .unwrap();
        let pkg_v2 = dir.path().join("v2.apepkg");
        auto_ape::store::pack_apepkg(&decl_v2, &src_dir, &pkg_v2).unwrap();

        let store = PackageStore::for_host(dir.path().join("store"), "autoedit").unwrap();
        let cat1 = auto_ape::sideload_apepkg(&store, 0, &pkg_v1, admit_package).unwrap();
        let cat2 = store
            .apply_with(cat1.revision(), Command::Update(&pkg_v2), admit_package)
            .unwrap();
        assert_eq!(cat2.active_version("acme.market_pkg"), Some("1.0.0"));

        let mut view = MarketplaceHostView::default();
        view.refresh(
            &cat2,
            vec![],
            vec![MarketplaceMonitorItem {
                plugin_id: "acme.market_pkg".into(),
                generation: 1,
                slice_count: 3,
                total_fuel: 420,
                last_fault: None,
            }],
        );
        assert_eq!(view.pending_approvals.len(), 1);
        assert_eq!(view.pending_approvals[0].new_permissions, vec!["editor.edit".to_string()]);
        assert!(view.snapshot_json().contains("\"total_fuel\":420"));

        let cat3 = MarketplaceHostView::approve_pending(&store, &cat2, "acme.market_pkg").unwrap();
        assert_eq!(cat3.active_version("acme.market_pkg"), Some("2.0.0"));

        let cat4 = MarketplaceHostView::disable_or_uninstall(&store, &cat3, "acme.market_pkg").unwrap();
        assert!(matches!(
            cat4.select_contribution(SYNTAX_POINT, ".mkt"),
            Err(auto_ape::Error::Permission(_))
        ));
    }

    #[test]
    fn ape_state_and_action_sideload_panel_approve_revoke_and_dev_sandbox() {
        let dir = tempfile::TempDir::new().unwrap();
        let store = PackageStore::for_host(dir.path(), "autoedit").unwrap();
        let payload_dir = dir.path().join("payload");
        std::fs::create_dir_all(&payload_dir).unwrap();
        std::fs::write(
            payload_dir.join("panel.json"),
            r#"{"id":"demo.panel","title":"Demo Panel","location":"left","view":{"kind":"text","value":"Hello APE UI"}}"#,
        )
        .unwrap();
        let decl = dir.path().join("pac.at");
        std::fs::write(
            &decl,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.uipkg"
  version: "1.0.0"
  host: "autoedit"
  permissions: ["ui.render"]
  contributes: [{ id: "p", point: "ui.panel/v1", language: "all", suffixes: [".any"], payload: "resource", file: "panel.json" }]
}
"#,
        )
        .unwrap();
        let apkg = dir.path().join("acme.uipkg-1.0.0.apepkg");
        auto_ape::store::pack_apepkg(&decl, &payload_dir, &apkg).unwrap();
        let cat = auto_ape::sideload_apepkg(&store, 0, &apkg, |_, _| Ok(())).unwrap();

        // Also simulate [DEV] sandbox state.json
        let dev_dir = dir.path().join("dev-sandbox");
        std::fs::create_dir_all(&dev_dir).unwrap();
        std::fs::write(
            dev_dir.join("state.json"),
            r#"{"dev_mode":true,"badge":"[DEV]","plugin_id":"acme.dev","active_version":"0.2.0","generation":2,"source_hash":"abc","last_diagnostic":null}"#,
        )
        .unwrap();

        let state: serde_json::Value =
            serde_json::from_str(&build_ape_state_json(&store, dir.path(), &cat, None)).unwrap();
        assert_eq!(state["ok"], true);
        assert_eq!(state["panels"][0]["title"], "Demo Panel");
        assert_eq!(state["panels"][0]["text_preview"], "Hello APE UI");
        assert_eq!(state["dev_sandbox"]["badge"], "[DEV]");
        assert_eq!(state["dev_sandbox"]["generation"], 2);
    }

    #[test]
    fn ape_diff_catalog_and_filter_runner_end_to_end() {
        let dir = tempfile::tempdir().unwrap();
        let store = PackageStore::for_host(dir.path().join("store"), "autoedit").unwrap();

        let filter_dir = dir.path().join("filter_pkg");
        std::fs::create_dir_all(&filter_dir).unwrap();
        std::fs::write(
            filter_dir.join("diff_filter.json"),
            r#"{"schema":"ape.diff-filter/v1","rules":[{"id":"ws","kind":"ignore_leading_trailing_ws"},{"id":"c","kind":"line_comment_prefixes","prefixes":["//"]}]}"#,
        )
        .unwrap();
        let filter_decl = filter_dir.join("pac.at");
        std::fs::write(
            &filter_decl,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.filters"
  version: "1.0.0"
  host: "autoedit"
  contributes: [{ id: "auto", point: "diff.filter/v1", language: "auto", suffixes: [".at"], payload: "resource", file: "diff_filter.json" }]
}"#,
        )
        .unwrap();
        let filter_apkg = dir.path().join("acme.filters.apepkg");
        auto_ape::store::pack_apepkg(&filter_decl, &filter_dir, &filter_apkg).unwrap();
        let cat = store
            .apply_with(0, auto_ape::Command::Install(&filter_apkg), |pkg, bytes| {
                admit_package_for_host("autoedit", pkg, bytes)
            })
            .unwrap();

        let cat_json: serde_json::Value =
            serde_json::from_str(&build_ape_diff_catalog_json(&cat)).unwrap();
        assert_eq!(cat_json["filters"].as_array().unwrap().len(), 1);
        assert_eq!(cat_json["filters"][0]["id"], "acme.filters");

        let left = dir.path().join("left.at");
        let right = dir.path().join("right.at");
        std::fs::write(&left, "fn main() {\n  // old\n  let a = 1\n}\n").unwrap();
        std::fs::write(&right, "fn main() {\n  // new\n  let a = 2\n}\n").unwrap();

        let cancel = AtomicBool::new(false);
        let missing = run_ape_diff_with_store(
            &store,
            &cat,
            left.to_str().unwrap(),
            dir.path().join("missing.at").to_str().unwrap(),
            3,
            "native",
            "auto",
            false,
            &cancel,
        );
        let mv: serde_json::Value = serde_json::from_str(&missing).unwrap();
        assert!(!mv["err"].as_str().unwrap().is_empty());

        let hidden = run_ape_diff_with_store(
            &store,
            &cat,
            left.to_str().unwrap(),
            right.to_str().unwrap(),
            1,
            "native",
            "auto",
            true,
            &cancel,
        );
        let hv: serde_json::Value = serde_json::from_str(&hidden).unwrap();
        assert_eq!(hv["active_filter"], "acme.filters");
        assert_eq!(hv["important_adds"], 1);
        assert_eq!(hv["important_dels"], 1);
        assert!(hv["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["imp"] == "important"));

        // Revoked filter disappears from catalog.
        let revoked = store
            .apply(cat.revision(), auto_ape::Command::Revoke("acme.filters"))
            .unwrap();
        let rev_json: serde_json::Value =
            serde_json::from_str(&build_ape_diff_catalog_json(&revoked)).unwrap();
        assert!(rev_json["filters"].as_array().unwrap().is_empty());
    }

    #[cfg(feature = "ape-av")]
    #[test]
    fn ape_diff_provider_abc_and_diagnostic_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let store = PackageStore::for_host(dir.path().join("store"), "autoedit").unwrap();

        let ok_src = br#"fn main(input str) str {
            return "{\"mode\":\"canonical_lines\",\"lines_a\":[\"{\\\"a\\\":1,\\\"b\\\":2}\"],\"lines_b\":[\"{\\\"a\\\":1,\\\"b\\\":3}\"],\"orig_line_a\":[4],\"orig_line_b\":[2],\"diagnostics\":[]}"
        }"#;
        let ok_abc = auto_ape::av::compile_text_str_abc(ok_src).unwrap();
        let pkg_dir = dir.path().join("prov_pkg");
        std::fs::create_dir_all(&pkg_dir).unwrap();
        std::fs::write(pkg_dir.join("diff.abc"), &ok_abc).unwrap();
        let decl = pkg_dir.join("pac.at");
        std::fs::write(
            &decl,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.json-diff"
  version: "1.0.0"
  host: "autoedit"
  permissions: ["code.abc"]
  contributes: [{ id: "json", point: "diff.provider/v1", language: "json", suffixes: [".json"], payload: "abc", file: "diff.abc" }]
}"#,
        )
        .unwrap();
        let apkg = dir.path().join("acme.json-diff.apepkg");
        auto_ape::store::pack_apepkg(&decl, &pkg_dir, &apkg).unwrap();
        let cat = store
            .apply_with(0, auto_ape::Command::Install(&apkg), |pkg, bytes| {
                admit_package_for_host("autoedit", pkg, bytes)
            })
            .unwrap();

        let left = dir.path().join("a.json");
        let right = dir.path().join("b.json");
        std::fs::write(&left, "{}").unwrap();
        std::fs::write(&right, "{}").unwrap();
        let cancel = AtomicBool::new(false);

        let res = run_ape_diff_with_store(
            &store,
            &cat,
            left.to_str().unwrap(),
            right.to_str().unwrap(),
            1,
            "auto",
            "",
            false,
            &cancel,
        );
        let rv: serde_json::Value = serde_json::from_str(&res).unwrap();
        assert_eq!(rv["active_provider"], "acme.json-diff");
        assert!(rv["ape_notice"].is_null());
        assert_eq!(rv["rows"][0]["orig_lo"], 4);
        assert_eq!(rv["rows"][0]["orig_ro"], 2);

        // Diagnostic fallback -> native text diff with structured notice.
        let diag_src = br#"fn main(input str) str {
            return "{\"mode\":\"canonical_lines\",\"lines_a\":[],\"lines_b\":[],\"orig_line_a\":[],\"orig_line_b\":[],\"diagnostics\":[\"syntax error\"]}"
        }"#;
        let diag_abc = auto_ape::av::compile_text_str_abc(diag_src).unwrap();
        let diag_dir = dir.path().join("diag_pkg");
        std::fs::create_dir_all(&diag_dir).unwrap();
        std::fs::write(diag_dir.join("diff.abc"), &diag_abc).unwrap();
        let diag_decl = diag_dir.join("pac.at");
        std::fs::write(
            &diag_decl,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.json-diag"
  version: "1.0.0"
  host: "autoedit"
  permissions: ["code.abc"]
  contributes: [{ id: "json", point: "diff.provider/v1", language: "json", suffixes: [".diag"], payload: "abc", file: "diff.abc" }]
}"#,
        )
        .unwrap();
        let diag_apkg = dir.path().join("acme.json-diag.apepkg");
        auto_ape::store::pack_apepkg(&diag_decl, &diag_dir, &diag_apkg).unwrap();
        let cat2 = store
            .apply_with(
                cat.revision(),
                auto_ape::Command::Install(&diag_apkg),
                |pkg, bytes| admit_package_for_host("autoedit", pkg, bytes),
            )
            .unwrap();
        let dl = dir.path().join("a.diag");
        let dr = dir.path().join("b.diag");
        std::fs::write(&dl, "x\n").unwrap();
        std::fs::write(&dr, "y\n").unwrap();
        let fb = run_ape_diff_with_store(
            &store,
            &cat2,
            dl.to_str().unwrap(),
            dr.to_str().unwrap(),
            1,
            "acme.json-diag",
            "",
            false,
            &cancel,
        );
        let fv: serde_json::Value = serde_json::from_str(&fb).unwrap();
        assert_eq!(fv["active_provider"], "");
        assert_eq!(fv["ape_notice"]["degraded"], true);
        assert_eq!(fv["ape_notice"]["code"], "provider_diagnostic");
        assert_eq!(fv["adds"], 1);
        assert_eq!(fv["dels"], 1);
    }

    #[cfg(feature = "ape-av")]
    #[test]
    fn ape_editor_tab_lifecycle_multi_instance_fault_and_revoke_e2e() {
        let dir = tempfile::TempDir::new().unwrap();
        let store = PackageStore::for_host(dir.path(), "autoedit").unwrap();
        let tabs = Mutex::new(auto_ape::EditorTabManager::new());

        let tab_src = br#"fn main(input str) str {
            return "{\"title\":\"CSV Table\",\"view\":{\"kind\":\"table\",\"id\":\"csv\",\"columns\":[{\"id\":\"k\",\"title\":\"Key\"},{\"id\":\"v\",\"title\":\"Val\"}],\"rows\":[{\"row_id\":\"1\",\"cells\":[{\"text\":\"a\",\"tone\":\"same\"},{\"text\":\"b\",\"tone\":\"modified\"}],\"source_line\":1,\"source_line_b\":2}],\"total_rows\":1,\"offset\":0,\"row_action\":\"jump\"},\"state\":{\"page\":1}}"
        }"#;
        let tab_abc = auto_ape::av::compile_text_str_abc(tab_src).unwrap();
        let pkg_dir = dir.path().join("csv_tab_pkg");
        std::fs::create_dir_all(&pkg_dir).unwrap();
        std::fs::write(pkg_dir.join("tab.abc"), &tab_abc).unwrap();
        let pac = pkg_dir.join("pac.at");
        std::fs::write(
            &pac,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.csv-tab"
  version: "1.0.0"
  host: "autoedit"
  permissions: ["ui.render", "code.abc"]
  contributes: [{ id: "csv-diff", point: "ui.editor_tab/v1", language: "csv", suffixes: [".csv"], payload: "abc", file: "tab.abc" }]
}"#,
        )
        .unwrap();
        let apkg = dir.path().join("acme.csv-tab.apepkg");
        auto_ape::store::pack_apepkg(&pac, &pkg_dir, &apkg).unwrap();
        let cat = store
            .apply_with(0, Command::Install(&apkg), |pkg, bytes| {
                admit_package_for_host("autoedit", pkg, bytes)
            })
            .unwrap();

        // Open two independent instances of the same plugin
        let o1: serde_json::Value = serde_json::from_str(&run_ape_tab_open_with_store(
            &store,
            &cat,
            &tabs,
            "acme.csv-tab",
            "csv-diff",
            "{\"file\":\"a.csv\"}",
        ))
        .unwrap();
        let o2: serde_json::Value = serde_json::from_str(&run_ape_tab_open_with_store(
            &store,
            &cat,
            &tabs,
            "acme.csv-tab",
            "csv-diff",
            "{\"file\":\"b.csv\"}",
        ))
        .unwrap();
        assert_eq!(o1["ok"], true);
        assert_eq!(o2["ok"], true);
        let id1 = o1["tab_id"].as_str().unwrap().to_string();
        let id2 = o2["tab_id"].as_str().unwrap().to_string();
        assert_ne!(id1, id2);
        assert_eq!(o1["view"]["kind"], "table");

        // Event on tab 1 bumps request_gen to 2; tab 2 remains at request_gen 1
        let e1: serde_json::Value = serde_json::from_str(&run_ape_tab_event_with_store(
            &store,
            &cat,
            &tabs,
            &id1,
            "sort",
            "{\"col\":\"k\"}",
        ))
        .unwrap();
        assert_eq!(e1["ok"], true);
        assert_eq!(e1["request_gen"], 2);
        let v2: serde_json::Value =
            serde_json::from_str(&run_ape_tab_view_with_tabs(&tabs, &id2)).unwrap();
        assert_eq!(v2["request_gen"], 1);

        // Close tab 1; tab 2 still works
        let c1: serde_json::Value =
            serde_json::from_str(&run_ape_tab_close_with_tabs(&tabs, &id1)).unwrap();
        assert_eq!(c1["closed"], true);
        let missing: serde_json::Value =
            serde_json::from_str(&run_ape_tab_view_with_tabs(&tabs, &id1)).unwrap();
        assert_eq!(missing["ok"], false);

        // Revoke plugin -> reconcile_catalog retires tab 2
        let revoked = store
            .apply_with(cat.revision(), Command::Revoke("acme.csv-tab"), |p, b| {
                admit_package_for_host("autoedit", p, b)
            })
            .unwrap();
        let retired = tabs.lock().unwrap().reconcile_catalog(&revoked);
        assert_eq!(retired, vec![id2.clone()]);
        let v2_after: serde_json::Value =
            serde_json::from_str(&run_ape_tab_view_with_tabs(&tabs, &id2)).unwrap();
        assert_eq!(v2_after["ok"], false);
        assert_eq!(v2_after["status"], "faulted");
    }

    #[test]
    fn ape_process_task_catalog_run_poll_problems_and_revoke_e2e() {
        let dir = tempfile::TempDir::new().unwrap();
        let store = PackageStore::for_host(dir.path(), "autoedit").unwrap();
        let tasks = Mutex::new(auto_ape::TaskManager::new());

        let helper = dir.path().join("task_helper.py");
        std::fs::write(
            &helper,
            r#"import sys, time
mode = sys.argv[1]
if mode == "check":
    sys.stdout.write("checking...\n")
    sys.stdout.flush()
    sys.stderr.write("src/app.at:9:2: error: type mismatch\n")
    sys.stderr.flush()
    sys.exit(1)
elif mode == "sleep":
    time.sleep(10)
"#,
        )
        .unwrap();

        let pkg_dir = dir.path().join("task_pkg");
        std::fs::create_dir_all(&pkg_dir).unwrap();
        let specs = vec![
            auto_ape::TaskSpec {
                id: "auto.check".into(),
                title: "Auto Check".into(),
                command: "python".into(),
                args: vec!["-u".into(), "task_helper.py".into(), "check".into()],
                cwd_rel: None,
                env: BTreeMap::new(),
                binary_sha256: None,
                timeout_ms: Some(10_000),
                max_output_bytes: Some(64 * 1024),
                problem_matcher: Some("auto".into()),
            },
            auto_ape::TaskSpec {
                id: "auto.sleep".into(),
                title: "Sleep".into(),
                command: "python".into(),
                args: vec!["-u".into(), "task_helper.py".into(), "sleep".into()],
                cwd_rel: None,
                env: BTreeMap::new(),
                binary_sha256: None,
                timeout_ms: Some(10_000),
                max_output_bytes: Some(64 * 1024),
                problem_matcher: None,
            },
        ];
        std::fs::write(pkg_dir.join("tasks.json"), serde_json::to_vec(&specs).unwrap()).unwrap();
        let pac = pkg_dir.join("pac.at");
        std::fs::write(
            &pac,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.dev-tasks"
  version: "1.0.0"
  host: "autoedit"
  permissions: ["process.task"]
  contributes: [{ id: "tasks", point: "process.task/v1", language: "auto", suffixes: [".at"], payload: "resource", file: "tasks.json" }]
}"#,
        )
        .unwrap();
        let apkg = dir.path().join("acme.dev-tasks.apepkg");
        auto_ape::store::pack_apepkg(&pac, &pkg_dir, &apkg).unwrap();
        let cat = store
            .apply_with(0, Command::Install(&apkg), |p, b| {
                admit_package_for_host("autoedit", p, b)
            })
            .unwrap();

        let cat_v: serde_json::Value =
            serde_json::from_str(&build_ape_task_catalog_json(&store, &cat)).unwrap();
        assert_eq!(cat_v["tasks"].as_array().unwrap().len(), 2);

        // Allowlist rejection
        let blocked: serde_json::Value = serde_json::from_str(&run_ape_task_run_with_store(
            &store,
            &cat,
            &tasks,
            "acme.dev-tasks",
            "auto.check",
            "[]",
            dir.path().to_str().unwrap(),
            &["auto"],
            None,
        ))
        .unwrap();
        assert_eq!(blocked["ok"], false);
        assert!(blocked["err"].as_str().unwrap().contains("allowlist"));

        // Run with python allowlist -> poll chunks + problems
        let started: serde_json::Value = serde_json::from_str(&run_ape_task_run_with_store(
            &store,
            &cat,
            &tasks,
            "acme.dev-tasks",
            "auto.check",
            "[]",
            dir.path().to_str().unwrap(),
            &["python"],
            None,
        ))
        .unwrap();
        let run_id = started["run_id"].as_str().unwrap().to_string();
        let mut final_poll = started;
        for _ in 0..80 {
            if final_poll["status"] != "running" {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
            final_poll =
                serde_json::from_str(&run_ape_task_poll_with_tasks(&tasks, &run_id, 0)).unwrap();
        }
        assert_eq!(final_poll["status"], "exited");
        assert_eq!(final_poll["exit_code"], 1);
        assert_eq!(final_poll["problems"][0]["line"], 9);
        assert_eq!(final_poll["problems"][0]["col"], 2);

        // Revoke kills running sleep task
        let sleep_start: serde_json::Value = serde_json::from_str(&run_ape_task_run_with_store(
            &store,
            &cat,
            &tasks,
            "acme.dev-tasks",
            "auto.sleep",
            "[]",
            dir.path().to_str().unwrap(),
            &["python"],
            None,
        ))
        .unwrap();
        let sleep_id = sleep_start["run_id"].as_str().unwrap().to_string();
        let revoked = store
            .apply_with(cat.revision(), Command::Revoke("acme.dev-tasks"), |p, b| {
                admit_package_for_host("autoedit", p, b)
            })
            .unwrap();
        let killed = tasks.lock().unwrap().reconcile_catalog(&revoked);
        assert_eq!(killed, vec![sleep_id.clone()]);
        let sleep_after: serde_json::Value =
            serde_json::from_str(&run_ape_task_poll_with_tasks(&tasks, &sleep_id, 0)).unwrap();
        assert_eq!(sleep_after["status"], "cancelled");
    }

    #[test]
    fn ape_editor_view_viewport_syntax_folding_override_and_decorations_e2e() {
        let dir = tempfile::TempDir::new().unwrap();
        let store = PackageStore::for_host(dir.path(), "autoedit").unwrap();

        let pkg_dir = dir.path().join("view_pkg");
        std::fs::create_dir_all(&pkg_dir).unwrap();
        std::fs::write(
            pkg_dir.join("syntax_v2.json"),
            br#"{"words":[{"word":"fn","category":"keyword"}],"line_comments":["//"],"block_comment":{"start":"/*","end":"*/"}}"#,
        )
        .unwrap();
        std::fs::write(
            pkg_dir.join("folding.json"),
            br#"[{"strategy":"marker_pair","start_prefix":"// #region","end_prefix":"// #endregion","kind":"region"}]"#,
        )
        .unwrap();
        std::fs::write(
            pkg_dir.join("decorations.json"),
            br#"[{"needle":"TODO","kind":"gutter_badge","text":"TODO","tone":"warning"}]"#,
        )
        .unwrap();
        let pac = pkg_dir.join("pac.at");
        std::fs::write(
            &pac,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.view-pack"
  version: "1.0.0"
  host: "autoedit"
  contributes: [
    { id: "syn2", point: "editor.syntax/v2", language: "auto", suffixes: [".at"], payload: "resource", file: "syntax_v2.json" },
    { id: "fold", point: "editor.folding/v1", language: "auto", suffixes: [".at"], payload: "resource", file: "folding.json" },
    { id: "dec", point: "editor.decoration/v1", language: "auto", suffixes: [".at"], payload: "resource", file: "decorations.json" }
  ]
}"#,
        )
        .unwrap();
        let apkg = dir.path().join("acme.view-pack.apepkg");
        auto_ape::store::pack_apepkg(&pac, &pkg_dir, &apkg).unwrap();
        let cat = store
            .apply_with(0, Command::Install(&apkg), |p, b| {
                admit_package_for_host("autoedit", p, b)
            })
            .unwrap();

        let mut fs = FontSystem::new();
        let cfg = crate::ui::code_editor::core::CodeEditorConfig {
            lang: "auto".to_string(),
            ..Default::default()
        };
        let core = CodeEditorCore::new("test-ape-view", cfg, &mut fs);
        core.set_text(
            "// #region demo\nfn a() /* open\n// TODO fix\n*/\n// #endregion\n",
            &mut fs,
        );

        // 1. Viewport syntax v2 with carry_state across two slices
        let s1: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
            &store,
            &cat,
            &core,
            "test-ape-view",
            1,
            2,
            "",
        ))
        .unwrap();
        assert_eq!(s1["ok"], true);
        assert_eq!(s1["next_state"], "block_comment");

        let s2: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
            &store,
            &cat,
            &core,
            "test-ape-view",
            2,
            4,
            "block_comment",
        ))
        .unwrap();
        assert_eq!(s2["ok"], true);
        assert!(s2["next_state"].is_null());

        // 2. Folding override + render
        let f1: serde_json::Value = serde_json::from_str(&run_ape_folding_with_core(
            &store,
            &cat,
            &core,
            "test-ape-view",
            0,
            0,
        ))
        .unwrap();
        assert_eq!(f1["ok"], true);
        assert_eq!(f1["ranges"][0]["start_line"], 0);
        assert_eq!(f1["ranges"][0]["end_line"], 4);

        // 3. Decorations projection into EditorDrawList
        let d1: serde_json::Value = serde_json::from_str(&run_ape_decorations_with_core(
            &store,
            &cat,
            &core,
            "test-ape-view",
            0,
            5,
        ))
        .unwrap();
        assert_eq!(d1["ok"], true);
        assert_eq!(d1["items"][0]["line"], 2);
        let list = crate::ui::code_editor::core::render::render(&core, &mut fs, 400.0, 300.0, None);
        assert_eq!(list.decorations.len(), 1);
        assert_eq!(list.decorations[0].text, "TODO");

        // 4. Revoke clears APE fold regions & decorations
        let revoked = store
            .apply_with(cat.revision(), Command::Revoke("acme.view-pack"), |p, b| {
                admit_package_for_host("autoedit", p, b)
            })
            .unwrap();
        let f_rev: serde_json::Value = serde_json::from_str(&run_ape_folding_with_core(
            &store,
            &revoked,
            &core,
            "test-ape-view",
            0,
            0,
        ))
        .unwrap();
        assert_eq!(f_rev["ok"], false);
        let d_rev: serde_json::Value = serde_json::from_str(&run_ape_decorations_with_core(
            &store,
            &revoked,
            &core,
            "test-ape-view",
            0,
            5,
        ))
        .unwrap();
        assert_eq!(d_rev["ok"], false);
        let list_after =
            crate::ui::code_editor::core::render::render(&core, &mut fs, 400.0, 300.0, None);
        assert!(list_after.decorations.is_empty());
    }

    #[test]
    fn ape_lsp_dual_track_outline_navigation_format_and_doc_hooks_e2e() {
        let dir = tempfile::TempDir::new().unwrap();
        let store = PackageStore::for_host(dir.path(), "autoedit").unwrap();
        let lsp_sessions = Mutex::new(auto_ape::LspSessionManager::new());
        let doc_events = Mutex::new(auto_ape::DocumentEventDispatcher::with_debounce(
            std::time::Duration::ZERO,
        ));

        let mock_py = dir.path().join("mock_lsp_ui.py");
        std::fs::write(
            &mock_py,
            r#"import json, sys

def read_msg():
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        s = line.decode("utf-8").strip()
        if not s:
            break
        if ":" in s:
            k, v = s.split(":", 1)
            headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length", "0"))
    body = sys.stdin.buffer.read(n)
    return json.loads(body.decode("utf-8"))

def send_msg(obj):
    raw = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {len(raw)}\r\n\r\n".encode("ascii") + raw)
    sys.stdout.buffer.flush()

while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    mid = msg.get("id")
    if method == "initialize":
        send_msg({"jsonrpc": "2.0", "id": mid, "result": {"capabilities": {"documentSymbolProvider": True}}})
    elif method == "textDocument/documentSymbol":
        send_msg({"jsonrpc": "2.0", "id": mid, "result": [{"name": "lsp_fn", "kind": 12, "range": {"start": {"line": 0, "character": 0}, "end": {"line": 2, "character": 1}}, "selectionRange": {"start": {"line": 0, "character": 3}, "end": {"line": 0, "character": 9}}}]})
    elif method == "textDocument/definition":
        send_msg({"jsonrpc": "2.0", "id": mid, "result": [{"uri": msg["params"]["textDocument"]["uri"], "range": {"start": {"line": 0, "character": 3}, "end": {"line": 0, "character": 9}}}]})
    elif method == "textDocument/formatting":
        send_msg({"jsonrpc": "2.0", "id": mid, "result": [{"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 2}}, "newText": "fn"}]})
"#,
        )
        .unwrap();

        // Install LSP plugin + fallback syntax outline plugin + on_did_save hook plugin
        let lsp_dir = dir.path().join("lsp_pkg");
        std::fs::create_dir_all(&lsp_dir).unwrap();
        let spec = auto_ape::LspServerSpec {
            id: "acme.lsp".into(),
            language: "auto".into(),
            command: "python".into(),
            args: vec!["-u".into(), "mock_lsp_ui.py".into()],
            binary_sha256: None,
            initialization_options: None,
        };
        std::fs::write(lsp_dir.join("lsp.json"), serde_json::to_vec(&spec).unwrap()).unwrap();
        let lsp_pac = lsp_dir.join("pac.at");
        std::fs::write(
            &lsp_pac,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.lsp-ui"
  version: "1.0.0"
  host: "autoedit"
  permissions: ["process.lsp"]
  contributes: [{ id: "lsp", point: "language.lsp/v1", language: "auto", suffixes: [".at"], payload: "resource", file: "lsp.json" }]
}"#,
        )
        .unwrap();
        let lsp_apkg = dir.path().join("acme.lsp-ui.apepkg");
        auto_ape::store::pack_apepkg(&lsp_pac, &lsp_dir, &lsp_apkg).unwrap();

        let out_dir = dir.path().join("out_pkg");
        std::fs::create_dir_all(&out_dir).unwrap();
        std::fs::write(
            out_dir.join("outline.json"),
            br#"[{"prefix":"fn ","level":1,"strip_prefix":true}]"#,
        )
        .unwrap();
        let out_pac = out_dir.join("pac.at");
        std::fs::write(
            &out_pac,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.out-ui"
  version: "1.0.0"
  host: "autoedit"
  activation_events: ["on_did_save:.at", "on_did_change:auto"]
  contributes: [{ id: "out", point: "editor.outline/v1", language: "auto", suffixes: [".at"], payload: "resource", file: "outline.json" }]
}"#,
        )
        .unwrap();
        let out_apkg = dir.path().join("acme.out-ui.apepkg");
        auto_ape::store::pack_apepkg(&out_pac, &out_dir, &out_apkg).unwrap();

        let cat = store
            .apply_with(0, Command::Install(&lsp_apkg), |p, b| {
                admit_package_for_host("autoedit", p, b)
            })
            .unwrap();
        let cat = store
            .apply_with(cat.revision(), Command::Install(&out_apkg), |p, b| {
                admit_package_for_host("autoedit", p, b)
            })
            .unwrap();

        let mut fs = FontSystem::new();
        let cfg = crate::ui::code_editor::core::CodeEditorConfig {
            lang: "auto".to_string(),
            ..Default::default()
        };
        let core = CodeEditorCore::new("test-lsp-ui", cfg, &mut fs);
        core.set_text("fn lsp_fn() {\n  lsp_fn()\n}\n", &mut fs);

        // 1. LSP active -> source == "lsp"
        let syms: serde_json::Value = serde_json::from_str(&run_ape_lsp_symbols_with_core(
            &store,
            &cat,
            &lsp_sessions,
            &core,
            "test-lsp-ui",
            "main.at",
            dir.path(),
            Some(&["python"]),
        ))
        .unwrap();
        assert_eq!(syms["ok"], true);
        assert_eq!(syms["source"], "lsp");
        assert_eq!(syms["outline"][0]["title"], "lsp_fn");

        // 2. Navigate & format
        let nav: serde_json::Value = serde_json::from_str(&run_ape_lsp_navigate_with_core(
            &store,
            &cat,
            &lsp_sessions,
            &core,
            "test-lsp-ui",
            "main.at",
            "definition",
            1,
            2,
            dir.path(),
            Some(&["python"]),
        ))
        .unwrap();
        assert_eq!(nav["ok"], true);
        assert_eq!(nav["locations"].as_array().unwrap().len(), 1);

        let fmt: serde_json::Value = serde_json::from_str(&run_ape_lsp_format_with_core(
            &store,
            &cat,
            &lsp_sessions,
            &core,
            "test-lsp-ui",
            "main.at",
            4,
            true,
            dir.path(),
            Some(&["python"]),
        ))
        .unwrap();
        assert_eq!(fmt["ok"], true);
        assert_eq!(fmt["edits"].as_array().unwrap().len(), 1);

        // 3. Document save hook dispatches to on_did_save:.at plugin and notifies LSP
        let ev: serde_json::Value = serde_json::from_str(&run_ape_doc_event_with_core(
            &cat,
            &lsp_sessions,
            &doc_events,
            &core,
            "test-lsp-ui",
            "did_save",
            "main.at",
            dir.path(),
        ))
        .unwrap();
        assert_eq!(ev["ok"], true);
        assert_eq!(ev["lsp_notified"], true);
        assert_eq!(ev["dispatched_plugins"][0], "acme.out-ui");

        // 4. Revoke LSP -> reconcile kills LSP session & symbols fall back to syntax_fallback
        let revoked = store
            .apply_with(cat.revision(), Command::Revoke("acme.lsp-ui"), |p, b| {
                admit_package_for_host("autoedit", p, b)
            })
            .unwrap();
        assert_eq!(lsp_sessions.lock().unwrap().reconcile_catalog(&revoked).len(), 1);
        let fb: serde_json::Value = serde_json::from_str(&run_ape_lsp_symbols_with_core(
            &store,
            &revoked,
            &lsp_sessions,
            &core,
            "test-lsp-ui",
            "main.at",
            dir.path(),
            Some(&["python"]),
        ))
        .unwrap();
        assert_eq!(fb["ok"], true);
        assert_eq!(fb["source"], "syntax_fallback");
        assert_eq!(fb["outline"][0]["title"], "lsp_fn() {");
    }

    #[test]
    fn plan008_auto_parser_dist_packages_e2e() {
        let dir = tempfile::tempdir().unwrap();
        let pkg_src_1 = dir.path().join("sql_v1");
        let pkg_src_2 = dir.path().join("sql_v2");
        std::fs::create_dir_all(&pkg_src_1).unwrap();
        std::fs::create_dir_all(&pkg_src_2).unwrap();

        let write_sql_pkg = |src_dir: &Path, version: &str, extra_kw: bool| -> std::path::PathBuf {
            let words = if extra_kw {
                r#"[{"word":"SELECT","category":"keyword"},{"word":"FROM","category":"keyword"},{"word":"WHERE","category":"keyword"}]"#
            } else {
                r#"[{"word":"SELECT","category":"keyword"},{"word":"FROM","category":"keyword"}]"#
            };
            std::fs::write(
                src_dir.join("syntax_v2.json"),
                format!(
                    r#"{{"words":{words},"line_comments":["--"],"string_delimiters":["'"],"highlight_numbers":true,"ignore_case":true}}"#
                ),
            )
            .unwrap();
            std::fs::write(
                src_dir.join("folding.json"),
                r#"[{"strategy":"indent_block","min_indent_step":2,"ignore_blank_lines":true,"comment_prefixes":["--"],"kind":"block"}]"#,
            )
            .unwrap();
            std::fs::write(
                src_dir.join("outline.json"),
                r#"[{"prefix":"CREATE TABLE ","level":1,"strip_prefix":true},{"prefix":"CREATE VIEW ","level":1,"strip_prefix":true}]"#,
            )
            .unwrap();
            let pac = src_dir.join("plugin.at");
            std::fs::write(
                &pac,
                format!(
                    r#"{{
  schema: "ape.plugin/v2"
  id: "acme.sql-plan008"
  version: "{version}"
  host: "autoedit"
  host_api: "1.0.0"
  contributes: [
    {{ id: "syntax", point: "editor.syntax/v2", payload: "resource", file: "syntax_v2.json", language: "sql", suffixes: [".sql"] }}
    {{ id: "folding", point: "editor.folding/v1", payload: "resource", file: "folding.json", language: "sql", suffixes: [".sql"] }}
    {{ id: "outline", point: "editor.outline/v1", payload: "resource", file: "outline.json", language: "sql", suffixes: [".sql"] }}
  ]
}}
"#
                ),
            )
            .unwrap();
            let out_pkg = dir.path().join(format!("sql-{version}.apepkg"));
            auto_ape::store::pack_apepkg(&pac, src_dir, &out_pkg).unwrap();
            out_pkg
        };

        let apkg_v1 = write_sql_pkg(&pkg_src_1, "0.1.0", false);
        let apkg_v2 = write_sql_pkg(&pkg_src_2, "0.2.0", true);
        let root = dir.path().join("host-root");
        let store = PackageStore::for_host(&root, "autoedit").unwrap();
        let cat1 = auto_ape::sideload_apepkg(&store, 0, &apkg_v1, |p, b| {
            admit_package_for_host("autoedit", p, b)
        })
        .unwrap();

        let mut fs = FontSystem::new();
        let cfg = crate::ui::code_editor::core::CodeEditorConfig {
            lang: "ape:.sql".to_string(),
            ..Default::default()
        };
        let core = CodeEditorCore::new("plan008-sql", cfg, &mut fs);
        core.set_text(
            "CREATE TABLE users\n  select id From users where id = 1;\n",
            &mut fs,
        );
        let v1_syn: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
            &store, &cat1, &core, "plan008-sql", 0, 10, "",
        ))
        .unwrap();
        assert_eq!(v1_syn["ok"], true);
        // Before upgrade, `where` is not highlighted as keyword (only 2 keywords: select, From).
        let kw_count_v1 = v1_syn["tokens"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["category"] == "keyword")
            .count();
        assert_eq!(kw_count_v1, 2);

        // Hot upgrade v0.1.0 -> v0.2.0 adds `WHERE`.
        let cat2 = store
            .apply_with(cat1.revision(), Command::Update(&apkg_v2), |p, b| {
                admit_package_for_host("autoedit", p, b)
            })
            .unwrap();
        let v2_syn: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
            &store, &cat2, &core, "plan008-sql", 0, 10, "",
        ))
        .unwrap();
        assert_eq!(v2_syn["ok"], true);
        let kw_count_v2 = v2_syn["tokens"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["category"] == "keyword")
            .count();
        assert_eq!(kw_count_v2, 3);

        let f_sql: serde_json::Value = serde_json::from_str(&run_ape_folding_with_core(
            &store, &cat2, &core, "plan008-sql", 0, 10,
        ))
        .unwrap();
        assert_eq!(f_sql["ok"], true);
        assert!(!f_sql["ranges"].as_array().unwrap().is_empty());

        let lsp_sessions = Arc::new(Mutex::new(auto_ape::LspSessionManager::new()));
        let out_sql: serde_json::Value = serde_json::from_str(&run_ape_lsp_symbols_with_core(
            &store,
            &cat2,
            &lsp_sessions,
            &core,
            "plan008-sql",
            "schema.sql",
            dir.path(),
            Some(&["sql"]),
        ))
        .unwrap();
        assert_eq!(out_sql["ok"], true);
        assert_eq!(out_sql["source"], "syntax_fallback");
        assert_eq!(out_sql["outline"][0]["title"], "users");

        // When PLAN008_AUTOEDIT_DIST is provided, sideload ALL 9 real `auto-parser pack-all` `.apepkg` files!
        if let Some(dist_raw) = std::env::var_os("PLAN008_AUTOEDIT_DIST") {
            let dist_dir = Path::new(&dist_raw);
            let real_root = dir.path().join("real-autoedit-root");
            let real_store = PackageStore::for_host(&real_root, "autoedit").unwrap();
            let mut rev = 0u64;
            let mut count = 0usize;
            for pkg_name in [
                "autodown.apepkg",
                "css.apepkg",
                "html.apepkg",
                "json.apepkg",
                "pymini.apepkg",
                "sql.apepkg",
                "toml.apepkg",
                "tsmini.apepkg",
                "yaml.apepkg",
            ] {
                let p = dist_dir.join(pkg_name);
                assert!(p.is_file(), "missing dist package `{}`", p.display());
                let cat = auto_ape::sideload_apepkg(&real_store, rev, &p, |pkg, bytes| {
                    admit_package_for_host("autoedit", pkg, bytes)
                })
                .unwrap();
                rev = cat.revision();
                count += 1;
            }
            assert_eq!(count, 9);
            let real_cat = real_store.catalog().unwrap();
            let state_json: serde_json::Value =
                serde_json::from_str(&build_ape_state_json(&real_store, &real_root, &real_cat, None))
                    .unwrap();
            assert_eq!(state_json["ok"], true);
            assert_eq!(state_json["installed"].as_array().unwrap().len(), 9);

            let lsp_mgr = Arc::new(Mutex::new(auto_ape::LspSessionManager::new()));
            let large_json = format!(
                "{{\n{}\n  \"tail\": true\n}}\n",
                (0..1200)
                    .map(|i| format!("  \"k{i}\": {{\n    \"v\": {i}\n  }},"))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            assert!(large_json.len() > 35_000);
            let sample_cases = [
                (".sql", "query.sql", "select id From users where active = true;\nCREATE TABLE docs (\n  id INT\n);\n", true, true, true),
                (".py", "app.py", "def greet(name):\n    if True:\n        return name\n", true, true, true),
                (".yaml", "cfg.yaml", "service:\n  name: \"api\"\n  port: 8080\n  tls: true\n", true, true, false),
                (".ts", "app.ts", "class App {\n  run(): number {\n    return 1;\n  }\n}\n", true, true, true),
                (".html", "page.html", "<html>\n  <style>\nbody { color: #111; }\n  </style>\n  <script>\nfunction go() {\n  return 1;\n}\n  </script>\n</html>\n", true, true, false),
                (".css", "site.css", "/* theme */\nbody {\n  color: #111827;\n}\n", true, true, false),
                (".toml", "cfg.toml", "[server]\nhost = \"127.0.0.1\"\n[server.tls]\nenabled = true\n", true, false, true),
                (".ad", "doc.ad", "# Title 1\nUse `code` here\n## Section\n### Detail\n", true, false, true),
                (".json", "big.json", large_json.as_str(), true, true, false),
            ];

            for (idx, (suf, fname, text, check_syn, check_fold, check_out)) in
                sample_cases.iter().enumerate()
            {
                let key = format!("plan008-real-{idx}");
                let cfg = crate::ui::code_editor::core::CodeEditorConfig {
                    lang: format!("ape:{suf}"),
                    ..Default::default()
                };
                let ed = CodeEditorCore::new(&key, cfg, &mut fs);
                ed.set_text(text, &mut fs);

                if *check_syn {
                    let (sl, el) = if *suf == ".json" { (1000, 1080) } else { (0, 64) };
                    let syn: serde_json::Value = serde_json::from_str(
                        &run_ape_syntax_viewport_with_core(&real_store, &real_cat, &ed, &key, sl, el, ""),
                    )
                    .unwrap();
                    assert_eq!(syn["ok"], true, "syntax failed for {suf}: {syn}");
                    assert!(
                        !syn["tokens"].as_array().unwrap().is_empty(),
                        "expected tokens for {suf}"
                    );
                }
                if *check_fold {
                    let (sl, el) = if *suf == ".json" { (0, 200) } else { (0, 64) };
                    let fld: serde_json::Value = serde_json::from_str(
                        &run_ape_folding_with_core(&real_store, &real_cat, &ed, &key, sl, el),
                    )
                    .unwrap();
                    assert_eq!(fld["ok"], true, "folding failed for {suf}: {fld}");
                    assert!(
                        !fld["ranges"].as_array().unwrap().is_empty(),
                        "expected fold ranges for {suf}"
                    );
                }
                if *check_out {
                    let out: serde_json::Value = serde_json::from_str(&run_ape_lsp_symbols_with_core(
                        &real_store,
                        &real_cat,
                        &lsp_mgr,
                        &ed,
                        &key,
                        fname,
                        dir.path(),
                        Some(&["auto"]),
                    ))
                    .unwrap();
                    assert_eq!(out["ok"], true, "outline failed for {suf}: {out}");
                    assert!(
                        !out["outline"].as_array().unwrap().is_empty(),
                        "expected outline items for {suf}"
                    );
                }
            }
        }
    }

    #[test]
    fn plan1433_editor_parser_v1_incremental_cst_diagnostics_and_gc() {
        let tmp = tempfile::tempdir().unwrap();
        let store_root = tmp.path().join("ape-store");
        let store = PackageStore::for_host(&store_root, "autoedit").unwrap();
        let grammars_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../auto-parser/grammars");

        // 1. Pack real `typescript` with `embed_apg: true` (emits `editor.parser/v1` + legacy JSON projections).
        let ts_pkg = tmp.path().join("typescript.apepkg");
        auto_parser_core::pack_grammar_dir(&auto_parser_core::PackOptions {
            grammar_dir: &grammars_root.join("typescript"),
            out_path: Some(&ts_pkg),
            id: None,
            version: None,
            language: None,
            suffixes: None,
            host: Some("autoedit"),
            host_api: None,
            publisher: None,
            sign_key: None,
            embed_apg: true,
            profile: None,
        })
        .expect("pack typescript with editor.parser/v1");

        // 2. Pack real `python` with `embed_apg: false` to verify legacy JSON fallback.
        let py_legacy_pkg = tmp.path().join("python-legacy.apepkg");
        auto_parser_core::pack_grammar_dir(&auto_parser_core::PackOptions {
            grammar_dir: &grammars_root.join("python"),
            out_path: Some(&py_legacy_pkg),
            id: None,
            version: None,
            language: None,
            suffixes: None,
            host: Some("autoedit"),
            host_api: None,
            publisher: None,
            sign_key: None,
            embed_apg: false,
            profile: None,
        })
        .expect("pack python legacy");

        let cat = store.apply(0, Command::Install(&ts_pkg)).unwrap();
        let cat = store
            .apply(cat.revision(), Command::Install(&py_legacy_pkg))
            .unwrap();

        let mut fs = FontSystem::new();
        let key = "plan1433-tsmini";
        let ed = CodeEditorCore::new(
            key,
            crate::ui::code_editor::core::CodeEditorConfig {
                lang: "ape:.ts".into(),
                ..Default::default()
            },
            &mut fs,
        );
        let src_v1 = "class Greeter {\n    greet(name: string): string {\n        return name;\n    }\n}\n\nfunction main(): number {\n    return 42;\n}\n";
        ed.set_text(src_v1, &mut fs);

        // First viewport highlight uses `apg_cst`.
        let syn1: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
            &store, &cat, &ed, key, 0, 20, "",
        ))
        .unwrap();
        assert_eq!(syn1["ok"], true, "tsmini syntax v1 failed: {syn1}");
        assert_eq!(syn1["source"], "apg_cst");
        assert!(!syn1["tokens"].as_array().unwrap().is_empty());

        // Incremental edit reuses BufferParserState and populates `last_stats`.
        let src_v2 = "class Greeter {\n    greet(name: string): string {\n        return name;\n    }\n}\n\nfunction main(): number {\n    return 99;\n}\n";
        ed.set_text(src_v2, &mut fs);
        let syn2: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
            &store, &cat, &ed, key, 0, 20, "",
        ))
        .unwrap();
        assert_eq!(syn2["ok"], true);
        assert_eq!(syn2["source"], "apg_cst");
        {
            let slot = ed.ape_parser_meta.lock().unwrap();
            let st = slot.as_ref().expect("buffer parser state retained");
            assert!(
                st.last_stats.is_some(),
                "expected incremental edit stats after set_text"
            );
        }
        assert!(
            crate::ui::code_editor::core::ape_parser::verify_buffer_parser_eq_fresh(key),
            "incremental CST must match fresh parse after edit"
        );

        // Folding via `apg_cst`.
        let fld: serde_json::Value =
            serde_json::from_str(&run_ape_folding_with_core(&store, &cat, &ed, key, 0, 20))
                .unwrap();
        assert_eq!(fld["ok"], true, "folding failed: {fld}");
        assert_eq!(fld["source"], "apg_cst");
        assert!(!fld["ranges"].as_array().unwrap().is_empty());

        // Nested CST outline (`class -> method`) via `apg_cst`.
        let lsp_mgr = Mutex::new(auto_ape::LspSessionManager::new());
        let sym: serde_json::Value = serde_json::from_str(&run_ape_lsp_symbols_with_core(
            &store,
            &cat,
            &lsp_mgr,
            &ed,
            key,
            "sample.ts",
            tmp.path(),
            Some(&["auto"]),
        ))
        .unwrap();
        assert_eq!(sym["ok"], true, "symbols failed: {sym}");
        assert_eq!(sym["source"], "tier_a");
        let syms = sym["symbols"].as_array().unwrap();
        let greeter = syms
            .iter()
            .find(|s| s["name"] == "Greeter")
            .expect("Greeter symbol present");
        assert!(
            !greeter["children"].as_array().unwrap().is_empty(),
            "expected nested method child inside Greeter: {greeter}"
        );

        // Syntax error input emits ERROR/MISSING diagnostics.
        ed.set_text("function broken( {\n    return ;\n", &mut fs);
        let _ = run_ape_syntax_viewport_with_core(&store, &cat, &ed, key, 0, 10, "");
        let diags: serde_json::Value = serde_json::from_str(&ed.ape_diagnostics_json()).unwrap();
        assert!(
            !diags.as_array().unwrap().is_empty(),
            "expected syntax diagnostics for broken tsmini input: {diags}"
        );

        // Legacy `pymini` pack (`embed_apg: false`) falls back cleanly to JSON projections.
        let py_key = "plan1433-py-legacy";
        let py_ed = CodeEditorCore::new(
            py_key,
            crate::ui::code_editor::core::CodeEditorConfig {
                lang: "ape:.py".into(),
                ..Default::default()
            },
            &mut fs,
        );
        py_ed.set_text("def hello():\n    return 1\n", &mut fs);
        let py_syn: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
            &store, &cat, &py_ed, py_key, 0, 10, "",
        ))
        .unwrap();
        assert_eq!(py_syn["ok"], true, "legacy pymini fallback failed: {py_syn}");
        assert!(py_syn.get("source").is_none());

        // INJ1 end-to-end: pack `autodown` + `json` with `embed_apg: true` and verify fenced JSON highlighting.
        let ad_pkg = tmp.path().join("autodown.apepkg");
        auto_parser_core::pack_grammar_dir(&auto_parser_core::PackOptions {
            grammar_dir: &grammars_root.join("autodown"),
            out_path: Some(&ad_pkg),
            id: None,
            version: None,
            language: None,
            suffixes: None,
            host: Some("autoedit"),
            host_api: None,
            publisher: None,
            sign_key: None,
            embed_apg: true,
            profile: None,
        })
        .expect("pack autodown with editor.parser/v1");
        let json_pkg = tmp.path().join("json.apepkg");
        auto_parser_core::pack_grammar_dir(&auto_parser_core::PackOptions {
            grammar_dir: &grammars_root.join("json"),
            out_path: Some(&json_pkg),
            id: None,
            version: None,
            language: None,
            suffixes: None,
            host: Some("autoedit"),
            host_api: None,
            publisher: None,
            sign_key: None,
            embed_apg: true,
            profile: None,
        })
        .expect("pack json with editor.parser/v1");
        let cat = store.apply(cat.revision(), Command::Install(&ad_pkg)).unwrap();
        let cat = store.apply(cat.revision(), Command::Install(&json_pkg)).unwrap();

        let ad_key = "plan1433-autodown-inj";
        let ad_ed = CodeEditorCore::new(
            ad_key,
            crate::ui::code_editor::core::CodeEditorConfig {
                lang: "ape:.ad".into(),
                ..Default::default()
            },
            &mut fs,
        );
        let ad_src = "# Demo\n\n```json\n{\"ok\": 42}\n```\n";
        ad_ed.set_text(ad_src, &mut fs);
        let ad_syn: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
            &store, &cat, &ad_ed, ad_key, 0, 10, "",
        ))
        .unwrap();
        assert_eq!(ad_syn["ok"], true, "autodown injection syntax failed: {ad_syn}");
        assert_eq!(ad_syn["source"], "apg_cst");
        let fence_start = ad_src.find("{\"ok\": 42}").unwrap();
        let fence_end = fence_start + "{\"ok\": 42}".len();
        let has_json_child_token = ad_syn["tokens"].as_array().unwrap().iter().any(|t| {
            let s = t["start"].as_u64().unwrap() as usize;
            let e = t["end"].as_u64().unwrap() as usize;
            let cat_name = t["category"].as_str().unwrap_or("");
            s >= fence_start && e <= fence_end && (cat_name == "number" || cat_name == "string")
        });
        assert!(
            has_json_child_token,
            "expected INJ1 json number/string token inside fenced block: {ad_syn}"
        );
        // `autodown` has outline.at without symbols.at, so it stays on Tier 0 `apg_cst`.
        let ad_sym: serde_json::Value = serde_json::from_str(&run_ape_lsp_symbols_with_core(
            &store,
            &cat,
            &lsp_mgr,
            &ad_ed,
            ad_key,
            "demo.ad",
            tmp.path(),
            Some(&["auto"]),
        ))
        .unwrap();
        assert_eq!(ad_sym["ok"], true, "autodown symbols failed: {ad_sym}");
        assert_eq!(ad_sym["source"], "apg_cst");

        // Uninstall & evict retired artifacts cleans cache entries for `tsmini`.
        let before_count = crate::ui::code_editor::core::ape_parser::live_artifact_count();
        assert!(before_count >= 1);
        let cat_un = store.apply(cat.revision(), Command::Uninstall(
            cat.select_contribution(auto_ape::EDITOR_PARSER_POINT, ".ts")
                .unwrap()
                .unwrap()
                .0
                .id(),
        ))
        .unwrap();
        crate::ui::code_editor::core::ape_parser::evict_retired_artifacts(&cat_un);
        let mut slot = ed.ape_parser_meta.lock().unwrap();
        if slot.as_ref().is_some_and(|st| st.is_retired(&cat_un)) {
            *slot = None;
        }
        assert!(slot.is_none(), "retired parser meta must be dropped");
        assert!(
            !crate::ui::code_editor::core::ape_parser::has_buffer_parser(key),
            "retired thread-local BufferParserState must be dropped"
        );
    }

    #[test]
    fn plan1434_tier_a_workspace_symbols_cross_file_nav_hover_and_fallback() {
        let tmp = tempfile::tempdir().unwrap();
        let store_root = tmp.path().join("ape-store");
        let store = PackageStore::for_host(&store_root, "autoedit").unwrap();
        let ws_dir = tmp.path().join("workspace");
        std::fs::create_dir_all(&ws_dir).unwrap();
        let lib_path = ws_dir.join("lib.ts");
        let main_path = ws_dir.join("main.ts");
        let lib_v1 = "// Adds one to input.\nfunction helper(x: number): number {\n    return x + 1;\n}\n\nclass Greeter {\n    greet(name: string): string {\n        return name;\n    }\n}\n";
        let lib_v2_body = "// Adds one to input.\nfunction helper(x: number): number {\n    let local = x + 2;\n    return local * 3;\n}\n\nclass Greeter {\n    greet(name: string): string {\n        return name;\n    }\n}\n";
        let lib_v3_sig = "// Adds one to input.\nfunction helper(x: number, y: number): number {\n    return x + y;\n}\n\nclass Greeter {\n    greet(name: string): string {\n        return name;\n    }\n}\n";
        let main_src = "function main(): number {\n    return helper(42);\n}\n";
        std::fs::write(&lib_path, lib_v1).unwrap();
        std::fs::write(&main_path, main_src).unwrap();

        let grammars_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../auto-parser/grammars");
        let ts_pkg = tmp.path().join("typescript.apepkg");
        auto_parser_core::pack_grammar_dir(&auto_parser_core::PackOptions {
            grammar_dir: &grammars_root.join("typescript"),
            out_path: Some(&ts_pkg),
            id: None,
            version: None,
            language: None,
            suffixes: None,
            host: Some("autoedit"),
            host_api: None,
            publisher: None,
            sign_key: None,
            embed_apg: true,
            profile: None,
        })
        .expect("pack typescript with symbols.sym1");
        let cat = store.apply(0, Command::Install(&ts_pkg)).unwrap();
        let plugin_id = cat
            .select_contribution(auto_ape::EDITOR_PARSER_POINT, ".ts")
            .unwrap()
            .unwrap()
            .0
            .id()
            .to_string();

        let mut fs = FontSystem::new();
        let lib_key = "plan1434-lib";
        let lib_ed = CodeEditorCore::new(
            lib_key,
            crate::ui::code_editor::core::CodeEditorConfig {
                lang: "ape:.ts".into(),
                ..Default::default()
            },
            &mut fs,
        );
        lib_ed.set_text(lib_v1, &mut fs);

        let main_key = "plan1434-main";
        let main_ed = CodeEditorCore::new(
            main_key,
            crate::ui::code_editor::core::CodeEditorConfig {
                lang: "ape:.ts".into(),
                ..Default::default()
            },
            &mut fs,
        );
        main_ed.set_text(main_src, &mut fs);

        let lsp_mgr = Mutex::new(auto_ape::LspSessionManager::new());
        let doc_events = Mutex::new(auto_ape::DocumentEventDispatcher::new());

        // 1. Nested symbols via `tier_a` (no external LSP installed).
        let lib_sym: serde_json::Value = serde_json::from_str(&run_ape_lsp_symbols_with_core(
            &store,
            &cat,
            &lsp_mgr,
            &lib_ed,
            lib_key,
            lib_path.to_str().unwrap(),
            &ws_dir,
            Some(&["auto"]),
        ))
        .unwrap();
        assert_eq!(lib_sym["ok"], true);
        assert_eq!(lib_sym["source"], "tier_a");
        let greeter = lib_sym["symbols"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == "Greeter")
            .expect("Greeter class present");
        assert!(greeter["children"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["name"] == "greet"));

        // 2. Cross-file definition jump from `helper` call in main.ts (0-based line 1, col 11).
        let def_res: serde_json::Value = serde_json::from_str(&run_ape_lsp_navigate_with_core(
            &store,
            &cat,
            &lsp_mgr,
            &main_ed,
            main_key,
            main_path.to_str().unwrap(),
            "definition",
            1,
            11,
            &ws_dir,
            Some(&["auto"]),
        ))
        .unwrap();
        assert_eq!(def_res["ok"], true, "definition failed: {def_res}");
        assert_eq!(def_res["source"], "tier_a");
        let def_locs = def_res["locations"].as_array().unwrap();
        assert!(
            def_locs.iter().any(|l| {
                l["uri"].as_str().unwrap_or("").ends_with("/lib.ts")
                    && l["range"]["start"]["line"] == 1
            }),
            "expected jump to lib.ts line 1: {def_res}"
        );
        assert!(
            def_res["hover"]["signature"]
                .as_str()
                .unwrap_or("")
                .contains("helper"),
            "expected hover signature for helper: {def_res}"
        );

        // 3. Cross-file references span both lib.ts and main.ts.
        let ref_res: serde_json::Value = serde_json::from_str(&run_ape_lsp_navigate_with_core(
            &store,
            &cat,
            &lsp_mgr,
            &main_ed,
            main_key,
            main_path.to_str().unwrap(),
            "references",
            1,
            11,
            &ws_dir,
            Some(&["auto"]),
        ))
        .unwrap();
        assert_eq!(ref_res["ok"], true);
        assert_eq!(ref_res["source"], "tier_a");
        let ref_locs = ref_res["locations"].as_array().unwrap();
        assert!(ref_locs
            .iter()
            .any(|l| l["uri"].as_str().unwrap_or("").ends_with("/lib.ts")));
        assert!(ref_locs
            .iter()
            .any(|l| l["uri"].as_str().unwrap_or("").ends_with("/main.ts")));

        // 4. Lightweight hover mode.
        let hover_res: serde_json::Value = serde_json::from_str(&run_ape_lsp_navigate_with_core(
            &store,
            &cat,
            &lsp_mgr,
            &main_ed,
            main_key,
            main_path.to_str().unwrap(),
            "hover",
            1,
            11,
            &ws_dir,
            Some(&["auto"]),
        ))
        .unwrap();
        assert_eq!(hover_res["ok"], true);
        assert_eq!(hover_res["source"], "tier_a");
        assert_eq!(
            hover_res["hover"]["doc_summary"].as_str(),
            Some("Adds one to input.")
        );

        // 5. Cold body edit keeps `cross_file_rebuilds` unchanged; signature edit increments it.
        let rebuilds_before =
            crate::ui::code_editor::core::ape_parser::workspace_index_cross_file_rebuilds(
                &ws_dir, &plugin_id,
            )
            .expect("workspace index live");
        lib_ed.set_text(lib_v2_body, &mut fs);
        let ev_body: serde_json::Value = serde_json::from_str(&run_ape_doc_event_with_store(
            Some(&store),
            &cat,
            &lsp_mgr,
            &doc_events,
            &lib_ed,
            lib_key,
            "did_save",
            lib_path.to_str().unwrap(),
            &ws_dir,
        ))
        .unwrap();
        assert_eq!(ev_body["ok"], true);
        assert_eq!(ev_body["tier_a_synced"], true);
        let rebuilds_after_body =
            crate::ui::code_editor::core::ape_parser::workspace_index_cross_file_rebuilds(
                &ws_dir, &plugin_id,
            )
            .unwrap();
        assert_eq!(
            rebuilds_after_body, rebuilds_before,
            "cold body edit must not rebuild cross-file index"
        );

        lib_ed.set_text(lib_v3_sig, &mut fs);
        let ev_sig: serde_json::Value = serde_json::from_str(&run_ape_doc_event_with_store(
            Some(&store),
            &cat,
            &lsp_mgr,
            &doc_events,
            &lib_ed,
            lib_key,
            "did_save",
            lib_path.to_str().unwrap(),
            &ws_dir,
        ))
        .unwrap();
        assert_eq!(ev_sig["ok"], true);
        assert_eq!(ev_sig["tier_a_synced"], true);
        let rebuilds_after_sig =
            crate::ui::code_editor::core::ape_parser::workspace_index_cross_file_rebuilds(
                &ws_dir, &plugin_id,
            )
            .unwrap();
        assert!(
            rebuilds_after_sig > rebuilds_before,
            "signature change must increment cross_file_rebuilds"
        );

        // 5b. Explicit external LSP overrides to source == "lsp"; revoking it falls back cleanly to "tier_a".
        let mock_py = ws_dir.join("mock_lsp_1434.py");
        std::fs::write(
            &mock_py,
            r#"import json, sys

def read_msg():
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        s = line.decode("utf-8").strip()
        if not s:
            break
        if ":" in s:
            k, v = s.split(":", 1)
            headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length", "0"))
    body = sys.stdin.buffer.read(n)
    return json.loads(body.decode("utf-8"))

def send_msg(obj):
    raw = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {len(raw)}\r\n\r\n".encode("ascii") + raw)
    sys.stdout.buffer.flush()

while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    mid = msg.get("id")
    if method == "initialize":
        send_msg({"jsonrpc": "2.0", "id": mid, "result": {"capabilities": {"documentSymbolProvider": True}}})
    elif method == "textDocument/documentSymbol":
        send_msg({"jsonrpc": "2.0", "id": mid, "result": [{"name": "lsp_override", "kind": 12, "range": {"start": {"line": 0, "character": 0}, "end": {"line": 1, "character": 1}}, "selectionRange": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 5}}}]})
    elif method == "textDocument/definition":
        send_msg({"jsonrpc": "2.0", "id": mid, "result": [{"uri": msg["params"]["textDocument"]["uri"], "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 5}}}]})
"#,
        )
        .unwrap();
        let lsp_dir = tmp.path().join("lsp_pkg_1434");
        std::fs::create_dir_all(&lsp_dir).unwrap();
        let spec = auto_ape::LspServerSpec {
            id: "acme.ts-lsp".into(),
            language: "tsmini".into(),
            command: "python".into(),
            args: vec!["-u".into(), "mock_lsp_1434.py".into()],
            binary_sha256: None,
            initialization_options: None,
        };
        std::fs::write(lsp_dir.join("lsp.json"), serde_json::to_vec(&spec).unwrap()).unwrap();
        let lsp_pac = lsp_dir.join("pac.at");
        std::fs::write(
            &lsp_pac,
            r#"{
  schema: "ape.plugin/v2"
  id: "acme.ts-lsp"
  version: "1.0.0"
  host: "autoedit"
  permissions: ["process.lsp"]
  contributes: [{ id: "lsp", point: "language.lsp/v1", language: "tsmini", suffixes: [".ts"], payload: "resource", file: "lsp.json" }]
}"#,
        )
        .unwrap();
        let lsp_apkg = tmp.path().join("acme.ts-lsp.apepkg");
        auto_ape::store::pack_apepkg(&lsp_pac, &lsp_dir, &lsp_apkg).unwrap();
        let cat_lsp = store
            .apply_with(cat.revision(), Command::Install(&lsp_apkg), |p, b| {
                admit_package_for_host("autoedit", p, b)
            })
            .unwrap();

        let lsp_sym: serde_json::Value = serde_json::from_str(&run_ape_lsp_symbols_with_core(
            &store,
            &cat_lsp,
            &lsp_mgr,
            &main_ed,
            main_key,
            main_path.to_str().unwrap(),
            &ws_dir,
            Some(&["python"]),
        ))
        .unwrap();
        assert_eq!(lsp_sym["ok"], true, "mock lsp symbols failed: {lsp_sym}");
        assert_eq!(lsp_sym["source"], "lsp");

        let lsp_def: serde_json::Value = serde_json::from_str(&run_ape_lsp_navigate_with_core(
            &store,
            &cat_lsp,
            &lsp_mgr,
            &main_ed,
            main_key,
            main_path.to_str().unwrap(),
            "definition",
            1,
            11,
            &ws_dir,
            Some(&["python"]),
        ))
        .unwrap();
        assert_eq!(lsp_def["ok"], true, "mock lsp definition failed: {lsp_def}");
        assert_eq!(lsp_def["source"], "lsp");

        // Revoke & reap external LSP -> automatic fallback back to Tier A.
        let cat_rev = store
            .apply(cat_lsp.revision(), Command::Revoke("acme.ts-lsp"))
            .unwrap();
        lsp_mgr.lock().unwrap().reconcile_catalog(&cat_rev);

        let fb_sym: serde_json::Value = serde_json::from_str(&run_ape_lsp_symbols_with_core(
            &store,
            &cat_rev,
            &lsp_mgr,
            &main_ed,
            main_key,
            main_path.to_str().unwrap(),
            &ws_dir,
            Some(&["python"]),
        ))
        .unwrap();
        assert_eq!(fb_sym["ok"], true);
        assert_eq!(fb_sym["source"], "tier_a");

        let fb_def: serde_json::Value = serde_json::from_str(&run_ape_lsp_navigate_with_core(
            &store,
            &cat_rev,
            &lsp_mgr,
            &main_ed,
            main_key,
            main_path.to_str().unwrap(),
            "definition",
            1,
            11,
            &ws_dir,
            Some(&["python"]),
        ))
        .unwrap();
        assert_eq!(fb_def["ok"], true);
        assert_eq!(fb_def["source"], "tier_a");

        // 6. Uninstall & evict drops workspace index cleanly.
        assert!(crate::ui::code_editor::core::ape_parser::live_workspace_index_count() >= 1);
        let cat_un = store
            .apply(cat_rev.revision(), Command::Uninstall(&plugin_id))
            .unwrap();
        crate::ui::code_editor::core::ape_parser::evict_retired_artifacts(&cat_un);
        assert_eq!(
            crate::ui::code_editor::core::ape_parser::live_workspace_index_count(),
            0,
            "retired WorkspaceSymbolIndex must be evicted on uninstall"
        );
    }

    #[cfg(windows)]
    fn process_rss_mb() -> f64 {
        #[repr(C)]
        #[allow(non_snake_case)]
        struct ProcessMemoryCounters {
            cb: u32,
            PageFaultCount: u32,
            PeakWorkingSetSize: usize,
            WorkingSetSize: usize,
            QuotaPeakPagedPoolUsage: usize,
            QuotaPagedPoolUsage: usize,
            QuotaPeakNonPagedPoolUsage: usize,
            QuotaNonPagedPoolUsage: usize,
            PagefileUsage: usize,
            PeakPagefileUsage: usize,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> *mut core::ffi::c_void;
            fn K32GetProcessMemoryInfo(
                process: *mut core::ffi::c_void,
                ppsmem_counters: *mut ProcessMemoryCounters,
                cb: u32,
            ) -> i32;
        }
        unsafe {
            let mut pmc: ProcessMemoryCounters = core::mem::zeroed();
            pmc.cb = core::mem::size_of::<ProcessMemoryCounters>() as u32;
            if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) != 0 {
                pmc.WorkingSetSize as f64 / (1024.0 * 1024.0)
            } else {
                0.0
            }
        }
    }

    #[cfg(not(windows))]
    fn process_rss_mb() -> f64 {
        0.0
    }

    fn find_0based_line_col(text: &str, needle: &str) -> (usize, usize) {
        let idx = text.rfind(needle).expect("needle present in source");
        let before = &text[..idx];
        let line = before.bytes().filter(|&b| b == b'\n').count();
        let col = before.rsplit('\n').next().unwrap_or(before).len();
        (line, col)
    }

    #[test]
    fn plan1435_mainstream_7_pack_matrix_hot_reload_benchmark_and_gc() {
        struct LangMatrixSpec {
            name: &'static str,
            ext: &'static str,
            lib_src: &'static str,
            main_src: &'static str,
            broken_src: &'static str,
            def_ident: &'static str,
        }

        const SPECS: &[LangMatrixSpec] = &[
            LangMatrixSpec {
                name: "python",
                ext: ".py",
                lib_src: "# Adds one to input.\ndef add_one(x: int) -> int:\n    return x + 1\n\nclass Box:\n    def get(self) -> int:\n        return 1\n",
                main_src: "from lib import add_one\n\ndef main() -> int:\n    return add_one(41)\n",
                broken_src: "def broken( :\n    return\n",
                def_ident: "add_one",
            },
            LangMatrixSpec {
                name: "c",
                ext: ".c",
                lib_src: "// Adds one to input.\nint add_one(int x) {\n    if (x > 0) {\n        return x + 1;\n    }\n    return 1;\n}\n",
                main_src: "#include \"lib.h\"\nint main(void) {\n    return add_one(41);\n}\n",
                broken_src: "int broken( { return ; }\n",
                def_ident: "add_one",
            },
            LangMatrixSpec {
                name: "shell",
                ext: ".sh",
                lib_src: "# Adds one.\nadd_one() {\n    if [ \"$1\" == \"ok\" ]; then\n        echo \"ok\"\n    fi\n    return 0\n}\n",
                main_src: "source \"./lib.sh\"\nmain() {\n    add_one\n}\n",
                broken_src: "if [ \"$x\" == \"1\" ; then\n",
                def_ident: "add_one",
            },
            LangMatrixSpec {
                name: "typescript",
                ext: ".ts",
                lib_src: "// Adds one to input.\nexport function add_one(x: number): number {\n    return x + 1;\n}\n\nexport class Box {\n    get(): number {\n        return 1;\n    }\n}\n",
                main_src: "import { add_one } from \"./lib\";\nexport function main(): number {\n    return add_one(41);\n}\n",
                broken_src: "export function broken( { return ; }\n",
                def_ident: "add_one",
            },
            LangMatrixSpec {
                name: "lua",
                ext: ".lua",
                lib_src: "-- Adds one.\nfunction add_one(x)\n    if x > 0 then\n        return x + 1\n    end\n    return 1\nend\n",
                main_src: "local h = require(\"lib\")\nfunction main()\n    return add_one(41)\nend\n",
                broken_src: "function broken( return\n",
                def_ident: "add_one",
            },
            LangMatrixSpec {
                name: "go",
                ext: ".go",
                lib_src: "package demo\n// Adds one.\nfunc add_one(x int) int {\n    if x > 0 {\n        return x + 1\n    }\n    return 1\n}\n",
                main_src: "package demo\nfunc main() int {\n    return add_one(41)\n}\n",
                broken_src: "func broken( { return }\n",
                def_ident: "add_one",
            },
            LangMatrixSpec {
                name: "rust",
                ext: ".rs",
                lib_src: "// Adds one.\npub fn add_one(x: usize) -> usize {\n    if x > 0 {\n        return x + 1;\n    }\n    1\n}\n",
                main_src: "use crate::lib;\npub fn main() -> usize {\n    add_one(41)\n}\n",
                broken_src: "pub fn broken( { return ; }\n",
                def_ident: "add_one",
            },
        ];

        let tmp = tempfile::tempdir().unwrap();
        let store_root = tmp.path().join("ape-store-1435");
        let store = PackageStore::for_host(&store_root, "autoedit").unwrap();
        let grammars_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../auto-parser/grammars");

        // 1. Pack & install all 7 mainstream packs simultaneously into ONE PackageStore (zero suffix conflict).
        let mut cat = store.catalog().unwrap();
        let mut plugin_ids: std::collections::BTreeMap<&'static str, String> =
            std::collections::BTreeMap::new();
        for spec in SPECS {
            let pkg_path = tmp.path().join(format!("{}.apepkg", spec.name));
            auto_parser_core::pack_grammar_dir(&auto_parser_core::PackOptions {
                grammar_dir: &grammars_root.join(spec.name),
                out_path: Some(&pkg_path),
                id: None,
                version: None,
                language: None,
                suffixes: None,
                host: Some("autoedit"),
                host_api: None,
                publisher: None,
                sign_key: None,
                embed_apg: true,
                profile: None,
            })
            .unwrap_or_else(|e| panic!("pack {} failed: {e}", spec.name));
            cat = store
                .apply(cat.revision(), Command::Install(&pkg_path))
                .unwrap_or_else(|e| panic!("install {} failed: {e}", spec.name));
            let pid = cat
                .select_contribution(auto_ape::EDITOR_PARSER_POINT, spec.ext)
                .unwrap()
                .unwrap_or_else(|| panic!("no editor.parser/v1 contribution for {}", spec.ext))
                .0
                .id()
                .to_string();
            plugin_ids.insert(spec.name, pid);
        }

        // 2. End-to-end syntax, folds, symbols, cross-file nav, hover, and error diagnostics for all 7 languages.
        let mut fs = FontSystem::new();
        let lsp_mgr = Mutex::new(auto_ape::LspSessionManager::new());
        for spec in SPECS {
            let ws_dir = tmp.path().join(format!("ws-{}", spec.name));
            std::fs::create_dir_all(&ws_dir).unwrap();
            let lib_name = format!("lib{}", spec.ext);
            let main_name = format!("main{}", spec.ext);
            let lib_path = ws_dir.join(&lib_name);
            let main_path = ws_dir.join(&main_name);
            std::fs::write(&lib_path, spec.lib_src).unwrap();
            std::fs::write(&main_path, spec.main_src).unwrap();

            let lib_key = format!("p1435-{}-lib", spec.name);
            let main_key = format!("p1435-{}-main", spec.name);
            let lang_tag = format!("ape:{}", spec.ext);
            let lib_ed = CodeEditorCore::new(
                &lib_key,
                crate::ui::code_editor::core::CodeEditorConfig {
                    lang: lang_tag.clone(),
                    ..Default::default()
                },
                &mut fs,
            );
            lib_ed.set_text(spec.lib_src, &mut fs);
            let main_ed = CodeEditorCore::new(
                &main_key,
                crate::ui::code_editor::core::CodeEditorConfig {
                    lang: lang_tag,
                    ..Default::default()
                },
                &mut fs,
            );
            main_ed.set_text(spec.main_src, &mut fs);

            let syn: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
                &store, &cat, &lib_ed, &lib_key, 0, 20, "",
            ))
            .unwrap();
            assert_eq!(syn["ok"], true, "{} syntax failed: {syn}", spec.name);
            assert_eq!(syn["source"], "apg_cst", "{} syntax source: {syn}", spec.name);
            assert!(!syn["tokens"].as_array().unwrap().is_empty(), "{} empty tokens", spec.name);

            let fld: serde_json::Value =
                serde_json::from_str(&run_ape_folding_with_core(&store, &cat, &lib_ed, &lib_key, 0, 20))
                    .unwrap();
            assert_eq!(fld["ok"], true, "{} fold failed: {fld}", spec.name);
            assert_eq!(fld["source"], "apg_cst", "{} fold source: {fld}", spec.name);
            assert!(!fld["ranges"].as_array().unwrap().is_empty(), "{} empty folds", spec.name);

            let sym: serde_json::Value = serde_json::from_str(&run_ape_lsp_symbols_with_core(
                &store,
                &cat,
                &lsp_mgr,
                &lib_ed,
                &lib_key,
                lib_path.to_str().unwrap(),
                &ws_dir,
                Some(&["auto"]),
            ))
            .unwrap();
            assert_eq!(sym["ok"], true, "{} symbols failed: {sym}", spec.name);
            assert_eq!(sym["source"], "tier_a", "{} symbols source: {sym}", spec.name);
            assert!(!sym["symbols"].as_array().unwrap().is_empty(), "{} empty symbols", spec.name);

            let (line, col) = find_0based_line_col(spec.main_src, spec.def_ident);
            let lib_suffix = format!("/{lib_name}");
            for mode in ["definition", "references", "hover"] {
                let nav: serde_json::Value = serde_json::from_str(&run_ape_lsp_navigate_with_core(
                    &store,
                    &cat,
                    &lsp_mgr,
                    &main_ed,
                    &main_key,
                    main_path.to_str().unwrap(),
                    mode,
                    line,
                    col,
                    &ws_dir,
                    Some(&["auto"]),
                ))
                .unwrap();
                assert_eq!(nav["ok"], true, "{} {mode} failed: {nav}", spec.name);
                assert_eq!(nav["source"], "tier_a", "{} {mode} source: {nav}", spec.name);
                if mode == "hover" {
                    assert!(
                        nav["hover"]["signature"].as_str().unwrap_or("").contains(spec.def_ident),
                        "{} hover missing {}: {nav}",
                        spec.name,
                        spec.def_ident
                    );
                } else {
                    let locs = nav["locations"].as_array().unwrap();
                    assert!(
                        locs.iter().any(|l| l["uri"].as_str().unwrap_or("").ends_with(&lib_suffix)),
                        "{} {mode} missing {lib_suffix}: {nav}",
                        spec.name
                    );
                }
            }

            // Broken syntax produces diagnostics.
            lib_ed.set_text(spec.broken_src, &mut fs);
            let _ = run_ape_syntax_viewport_with_core(&store, &cat, &lib_ed, &lib_key, 0, 10, "");
            let diags: serde_json::Value = serde_json::from_str(&lib_ed.ape_diagnostics_json()).unwrap();
            assert!(!diags.as_array().unwrap().is_empty(), "{} broken input had no diagnostics", spec.name);
        }

        // 3. 100KB+ local edit p95 + working-set RSS benchmark (python, c, rust).
        fn gen_py(n: usize) -> String {
            (0..n)
                .map(|i| {
                    format!(
                        "def func_{i:04}(x: int) -> int:\n    total = x + {i}\n    if total > 10:\n        return total\n    return 0\n\n"
                    )
                })
                .collect()
        }
        fn gen_c(n: usize) -> String {
            (0..n)
                .map(|i| {
                    format!(
                        "int func_{i:04}(int x) {{\n    int total = x + {i};\n    if (total > 10) {{\n        return total;\n    }}\n    return 0;\n}}\n\n"
                    )
                })
                .collect()
        }
        fn gen_rs(n: usize) -> String {
            (0..n)
                .map(|i| {
                    format!(
                        "pub fn func_{i:04}(x: usize) -> usize {{\n    let total = x + {i};\n    if total > 10 {{\n        return total;\n    }}\n    0\n}}\n\n"
                    )
                })
                .collect()
        }
        let bench_cases: [(&str, &str, fn(usize) -> String, &str); 3] = [
            ("python", ".py", gen_py, "return 0"),
            ("c", ".c", gen_c, "return 0;"),
            ("rust", ".rs", gen_rs, "    0\n"),
        ];
        for (lang, ext, gen, needle) in bench_cases {
            let mut count = 800usize;
            let mut doc = gen(count);
            while doc.len() < 105_000 {
                count += 100;
                doc = gen(count);
            }
            let key = format!("p1435-bench-{lang}");
            let ed = CodeEditorCore::new(
                &key,
                crate::ui::code_editor::core::CodeEditorConfig {
                    lang: format!("ape:{ext}"),
                    ..Default::default()
                },
                &mut fs,
            );
            ed.set_text(&doc, &mut fs);
            let warm: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
                &store, &cat, &ed, &key, 0, 40, "",
            ))
            .unwrap();
            assert_eq!(warm["source"], "apg_cst");

            let edit_pos = doc.find(needle).unwrap();
            let mut parse_times_ms = Vec::with_capacity(20);
            let mut layout_times_ms = Vec::with_capacity(20);
            for step in 0..20usize {
                let repl = match lang {
                    "python" => format!("return {}", step % 9),
                    "c" => format!("return {};", step % 9),
                    _ => format!("    {}\n", step % 9),
                };
                doc.replace_range(edit_pos..edit_pos + needle.len(), &repl);
                // Keep needle length constant across iterations.
                assert_eq!(repl.len(), needle.len());
                let t_layout = std::time::Instant::now();
                ed.set_text(&doc, &mut fs);
                layout_times_ms.push(t_layout.elapsed().as_secs_f64() * 1000.0);
                let t_parse = std::time::Instant::now();
                let res: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
                    &store, &cat, &ed, &key, 0, 40, "",
                ))
                .unwrap();
                parse_times_ms.push(t_parse.elapsed().as_secs_f64() * 1000.0);
                assert_eq!(res["ok"], true);
                assert_eq!(res["source"], "apg_cst");
            }
            assert!(
                crate::ui::code_editor::core::ape_parser::verify_buffer_parser_eq_fresh(&key),
                "{lang} incremental CST diverged from fresh after 20 edits"
            );
            parse_times_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
            layout_times_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let p50 = parse_times_ms[parse_times_ms.len() / 2];
            let p95 = parse_times_ms[((parse_times_ms.len() as f64 * 0.95).ceil() as usize).min(parse_times_ms.len()) - 1];
            let l_p95 = layout_times_ms[((layout_times_ms.len() as f64 * 0.95).ceil() as usize).min(layout_times_ms.len()) - 1];
            let rss_mb = process_rss_mb();
            println!(
                "[PLAN-1435 BENCH] lang={lang} bytes={} parse_p50_ms={p50:.2} parse_p95_ms={p95:.2} layout_p95_ms={l_p95:.2} rss_mb={rss_mb:.2}",
                doc.len()
            );
            let budget_ms = if cfg!(debug_assertions) { 500.0 } else { 30.0 };
            assert!(p95 < budget_ms, "{lang} parse_p95 {p95:.2}ms exceeded {budget_ms:.0}ms budget");
        }

        // 4. Hot-reload Python v0.1.0 -> v0.2.0.
        let py_v2 = tmp.path().join("python-v2.apepkg");
        auto_parser_core::pack_grammar_dir(&auto_parser_core::PackOptions {
            grammar_dir: &grammars_root.join("python"),
            out_path: Some(&py_v2),
            id: None,
            version: Some("0.2.0"),
            language: None,
            suffixes: None,
            host: Some("autoedit"),
            host_api: None,
            publisher: None,
            sign_key: None,
            embed_apg: true,
            profile: None,
        })
        .unwrap();
        let prev_rev = cat.revision();
        cat = store.apply(prev_rev, Command::Update(&py_v2)).unwrap();
        assert!(cat.revision() > prev_rev);
        let py_hot_key = "p1435-py-hot";
        let py_hot_ed = CodeEditorCore::new(
            py_hot_key,
            crate::ui::code_editor::core::CodeEditorConfig {
                lang: "ape:.py".into(),
                ..Default::default()
            },
            &mut fs,
        );
        py_hot_ed.set_text("def hot() -> int:\n    return 2\n", &mut fs);
        let py_hot_syn: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
            &store, &cat, &py_hot_ed, py_hot_key, 0, 10, "",
        ))
        .unwrap();
        assert_eq!(py_hot_syn["source"], "apg_cst");

        // 5. Tamper rejection: 1-byte flip in v0.3.0 archive payload must be rejected while v0.2.0 stays active.
        let py_v3 = tmp.path().join("python-v3-tampered.apepkg");
        auto_parser_core::pack_grammar_dir(&auto_parser_core::PackOptions {
            grammar_dir: &grammars_root.join("python"),
            out_path: Some(&py_v3),
            id: None,
            version: Some("0.3.0"),
            language: None,
            suffixes: None,
            host: Some("autoedit"),
            host_api: None,
            publisher: None,
            sign_key: None,
            embed_apg: true,
            profile: None,
        })
        .unwrap();
        let mut tampered_bytes = std::fs::read(&py_v3).unwrap();
        let flip_idx = tampered_bytes.len() / 2;
        tampered_bytes[flip_idx] ^= 0xFF;
        std::fs::write(&py_v3, &tampered_bytes).unwrap();
        assert!(
            store.apply(cat.revision(), Command::Update(&py_v3)).is_err(),
            "tampered v0.3.0 update must be rejected"
        );
        let py_after_tamper: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
            &store, &cat, &py_hot_ed, py_hot_key, 0, 10, "",
        ))
        .unwrap();
        assert_eq!(py_after_tamper["source"], "apg_cst");

        // 6. Revoke Rust & evict retired artifacts.
        let rust_id = plugin_ids.get("rust").unwrap().clone();
        cat = store.apply(cat.revision(), Command::Revoke(&rust_id)).unwrap();
        crate::ui::code_editor::core::ape_parser::evict_retired_artifacts(&cat);
        assert!(cat.select_contribution(auto_ape::EDITOR_PARSER_POINT, ".rs").is_err());

        // 7. Uninstall all 7 plugins & assert zero leaked artifacts and workspace indices.
        for pid in plugin_ids.values() {
            if cat.active_version(pid).is_some() {
                cat = store.apply(cat.revision(), Command::Uninstall(pid)).unwrap();
            }
        }
        crate::ui::code_editor::core::ape_parser::evict_retired_artifacts(&cat);
        assert_eq!(
            crate::ui::code_editor::core::ape_parser::live_artifact_count(),
            0,
            "all APG artifacts must be evicted after uninstalling all 7 packs"
        );
        assert_eq!(
            crate::ui::code_editor::core::ape_parser::live_workspace_index_count(),
            0,
            "all WorkspaceSymbolIndex entries must be evicted after uninstalling all 7 packs"
        );
    }

    #[test]
    fn plan026_wave8_packs_and_markdown_fenced_injection_e2e() {
        let tmp = tempfile::tempdir().unwrap();
        let grammars_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../auto-parser/grammars");
        if !grammars_root.join("markdown").is_dir() {
            panic!(
                "missing auto-parser/grammars/markdown at {}",
                grammars_root.display()
            );
        }

        let store_root = tmp.path().join("wave8-store");
        let store = PackageStore::for_host(&store_root, "autoedit").unwrap();
        let mut cat = store.catalog().unwrap();
        let mut plugin_ids: Vec<String> = Vec::new();
        let pack_langs = [
            "markdown",
            "cpp",
            "java",
            "dockerfile",
            "python",
            "rust",
            "typescript",
            "go",
            "shell",
            "json",
            "sql",
            "yaml",
        ];
        for lang in pack_langs {
            let pkg_path = tmp.path().join(format!("{lang}.apepkg"));
            let summary = auto_parser_core::pack_grammar_dir(&auto_parser_core::PackOptions {
                grammar_dir: &grammars_root.join(lang),
                out_path: Some(&pkg_path),
                id: None,
                version: None,
                language: None,
                suffixes: None,
                host: Some("autoedit"),
                host_api: None,
                publisher: None,
                sign_key: None,
                embed_apg: true,
                profile: None,
            })
            .unwrap_or_else(|e| panic!("pack {lang} failed: {e}"));
            cat = store.apply(cat.revision(), Command::Install(&pkg_path)).unwrap();
            plugin_ids.push(summary.id);
        }

        let mut fs = crate::ui::code_editor::core::FontSystem::new();
        let lsp_mgr = Arc::new(Mutex::new(auto_ape::LspSessionManager::new()));

        // 1. Verify cpp, java, and extensionless Dockerfile syntax/fold/outline/Tier A nav/eq_fresh.
        struct Wave8Spec {
            name: &'static str,
            lib_lang_hint: &'static str,
            main_lang_hint: &'static str,
            lib_file: &'static str,
            lib_src: &'static str,
            main_file: &'static str,
            main_src: &'static str,
            def_ident: &'static str,
            edit_needle: &'static str,
            edit_repl: &'static str,
        }
        let specs = [
            Wave8Spec {
                name: "cpp",
                lib_lang_hint: "ape:.cpp",
                main_lang_hint: "ape:.cpp",
                lib_file: "helper.cpp",
                lib_src: "namespace demo {\nint add_one(int x) {\n    return x + 1;\n}\n}\n",
                main_file: "main.cpp",
                main_src: "#include \"helper.hpp\"\nint main() {\n    return add_one(41);\n}\n",
                def_ident: "add_one",
                edit_needle: "x + 1",
                edit_repl: "x + 2",
            },
            Wave8Spec {
                name: "java",
                lib_lang_hint: "ape:.java",
                main_lang_hint: "ape:.java",
                lib_file: "Helper.java",
                lib_src: "public class Helper {\n    public int addOne(int x) {\n        return x + 1;\n    }\n}\n",
                main_file: "Main.java",
                main_src: "public class Main {\n    public int run() {\n        return addOne(41);\n    }\n}\n",
                def_ident: "addOne",
                edit_needle: "x + 1",
                edit_repl: "x + 2",
            },
            Wave8Spec {
                name: "dockerfile",
                lib_lang_hint: "ape:Dockerfile",
                main_lang_hint: "ape:Dockerfile.prod",
                lib_file: "Dockerfile",
                lib_src: "FROM alpine:3.20 AS builder\nARG APP_VER=1\nENV MODE=prod\nWORKDIR /app\n",
                main_file: "Dockerfile.prod",
                main_src: "FROM alpine:3.20 AS prod\nCOPY --from=builder /app /app\nRUN echo $APP_VER\n",
                def_ident: "builder",
                edit_needle: "MODE=prod",
                edit_repl: "MODE=stage",
            },
        ];
        for spec in specs {
            let ws_dir = tmp.path().join(format!("ws-{}", spec.name));
            std::fs::create_dir_all(&ws_dir).unwrap();
            let lib_path = ws_dir.join(spec.lib_file);
            let main_path = ws_dir.join(spec.main_file);
            std::fs::write(&lib_path, spec.lib_src).unwrap();
            std::fs::write(&main_path, spec.main_src).unwrap();

            let lib_key = format!("p026-{}-lib", spec.name);
            let main_key = format!("p026-{}-main", spec.name);
            let lib_ed = CodeEditorCore::new(
                &lib_key,
                crate::ui::code_editor::core::CodeEditorConfig {
                    lang: spec.lib_lang_hint.into(),
                    ..Default::default()
                },
                &mut fs,
            );
            let main_ed = CodeEditorCore::new(
                &main_key,
                crate::ui::code_editor::core::CodeEditorConfig {
                    lang: spec.main_lang_hint.into(),
                    ..Default::default()
                },
                &mut fs,
            );
            lib_ed.set_text(spec.lib_src, &mut fs);
            main_ed.set_text(spec.main_src, &mut fs);

            let syn: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
                &store, &cat, &lib_ed, &lib_key, 0, 50, "",
            ))
            .unwrap();
            assert_eq!(syn["ok"], true, "{} syn failed: {syn}", spec.name);
            assert_eq!(syn["source"], "apg_cst", "{} syn source: {syn}", spec.name);

            let fld: serde_json::Value = serde_json::from_str(&run_ape_folding_with_core(
                &store, &cat, &lib_ed, &lib_key, 0, 50,
            ))
            .unwrap();
            assert_eq!(fld["ok"], true, "{} fold failed: {fld}", spec.name);

            let sym: serde_json::Value = serde_json::from_str(&run_ape_lsp_symbols_with_core(
                &store,
                &cat,
                &lsp_mgr,
                &lib_ed,
                &lib_key,
                lib_path.to_str().unwrap(),
                &ws_dir,
                Some(&["auto"]),
            ))
            .unwrap();
            assert_eq!(sym["ok"], true, "{} sym failed: {sym}", spec.name);
            assert_eq!(sym["source"], "tier_a", "{} sym source: {sym}", spec.name);

            let (line, col) = find_0based_line_col(spec.main_src, spec.def_ident);
            let nav: serde_json::Value = serde_json::from_str(&run_ape_lsp_navigate_with_core(
                &store,
                &cat,
                &lsp_mgr,
                &main_ed,
                &main_key,
                main_path.to_str().unwrap(),
                "definition",
                line,
                col,
                &ws_dir,
                Some(&["auto"]),
            ))
            .unwrap();
            assert_eq!(nav["ok"], true, "{} def failed: {nav}", spec.name);
            assert_eq!(nav["source"], "tier_a", "{} def source: {nav}", spec.name);
            let expected_suffix = format!("/{}", spec.lib_file);
            assert!(
                nav["locations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|l| l["uri"].as_str().unwrap_or("").ends_with(&expected_suffix)),
                "{} def missing {expected_suffix}: {nav}",
                spec.name
            );

            // Live edit stays eq_fresh.
            let edited = spec.lib_src.replace(spec.edit_needle, spec.edit_repl);
            lib_ed.set_text(&edited, &mut fs);
            let syn2: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
                &store, &cat, &lib_ed, &lib_key, 0, 50, "",
            ))
            .unwrap();
            assert_eq!(syn2["source"], "apg_cst");
            assert!(
                crate::ui::code_editor::core::ape_parser::verify_buffer_parser_eq_fresh(&lib_key),
                "{} incremental CST diverged after live edit",
                spec.name
            );
        }

        // 2. Verify `.md` multi-language fenced INJ1 joint highlighting + live edit.
        let md_key = "p026-markdown-inj";
        let md_ed = CodeEditorCore::new(
            md_key,
            crate::ui::code_editor::core::CodeEditorConfig {
                lang: "ape:.md".into(),
                ..Default::default()
            },
            &mut fs,
        );
        let md_src = concat!(
            "# Guide\n\n",
            "```py\ndef hi() -> int:\n    return 1\n```\n\n",
            "```c++\nint add(int a) { return a; }\n```\n\n",
            "```rs\npub fn ok() -> bool { true }\n```\n\n",
            "```java\npublic class App { int v() { return 7; } }\n```\n\n",
            "```bash\nfn() { echo \"hi\"; }\n```\n\n",
            "```ts\nexport function f(): number { return 2; }\n```\n\n",
            "~~~docker\nFROM alpine:3.20 AS run\nENV X=1\n~~~\n\n",
            "```json\n{\"ok\": 42}\n```\n",
        );
        md_ed.set_text(md_src, &mut fs);
        let md_syn: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
            &store, &cat, &md_ed, md_key, 0, 60, "",
        ))
        .unwrap();
        assert_eq!(md_syn["ok"], true, "markdown syn failed: {md_syn}");
        assert_eq!(md_syn["source"], "apg_cst");
        let tokens = md_syn["tokens"].as_array().unwrap();
        for (snippet, expected_cat) in [
            ("def hi()", "keyword"),
            ("int add", "type"),
            ("pub fn", "keyword"),
            ("public class", "keyword"),
            ("\"hi\"", "string"),
            ("export function", "keyword"),
            ("FROM alpine", "keyword"),
            ("42", "number"),
        ] {
            let start = md_src.find(snippet).unwrap();
            let end = start + snippet.len();
            assert!(
                tokens.iter().any(|t| {
                    let ts = t["start"].as_u64().unwrap() as usize;
                    let te = t["end"].as_u64().unwrap() as usize;
                    let cat_name = t["category"].as_str().unwrap_or("");
                    ts >= start && te <= end && cat_name == expected_cat
                }),
                "expected `{expected_cat}` token inside `{snippet}` fence: {md_syn}"
            );
        }

        // Edit inside python fence and verify joint highlighting stays valid.
        let md_edited = md_src.replace("return 1", "return 99");
        md_ed.set_text(&md_edited, &mut fs);
        let md_syn2: serde_json::Value = serde_json::from_str(&run_ape_syntax_viewport_with_core(
            &store, &cat, &md_ed, md_key, 0, 60, "",
        ))
        .unwrap();
        assert_eq!(md_syn2["ok"], true);
        assert_eq!(md_syn2["source"], "apg_cst");
        assert!(
            crate::ui::code_editor::core::ape_parser::verify_buffer_parser_eq_fresh(md_key),
            "markdown incremental CST diverged after fence edit"
        );

        // 3. Uninstall all Wave VIII test plugins and verify zero leaked caches/indices.
        for pid in &plugin_ids {
            if cat.active_version(pid).is_some() {
                cat = store.apply(cat.revision(), Command::Uninstall(pid)).unwrap();
            }
        }
        crate::ui::code_editor::core::ape_parser::evict_retired_artifacts(&cat);
        assert_eq!(
            crate::ui::code_editor::core::ape_parser::live_artifact_count(),
            0,
            "all APG artifacts must be evicted after uninstalling Wave VIII packs"
        );
        assert_eq!(
            crate::ui::code_editor::core::ape_parser::live_workspace_index_count(),
            0,
            "all WorkspaceSymbolIndex entries must be evicted after uninstalling Wave VIII packs"
        );
    }

    #[test]
    fn m6_perf_ape_doc_event_skips_full_text_when_debounced_or_unsubscribed() {
        let dir = tempfile::tempdir().unwrap();
        let cat = auto_ape::Catalog::default();
        let store = auto_ape::PackageStore::new(dir.path().join("store"));
        let doc_events = std::sync::Mutex::new(auto_ape::DocumentEventDispatcher::with_debounce(
            std::time::Duration::from_millis(500),
        ));
        let lsp_sessions = std::sync::Mutex::new(auto_ape::LspSessionManager::new());
        let mut fs = cosmic_text::FontSystem::new();
        let core = crate::ui::code_editor::core::CodeEditorCore::new(
            "m6-ape-lazy",
            crate::ui::code_editor::core::CodeEditorConfig {
                lang: "plain".into(),
                ..Default::default()
            },
            &mut fs,
        );
        core.set_text(&"hello world\n".repeat(4000), &mut fs);
        let _ = crate::ui::frame_bench::m6_take_ape_text_reads();
        let raw = super::run_ape_doc_event_with_store(
            Some(&store),
            &cat,
            &lsp_sessions,
            &doc_events,
            &core,
            "m6-ape-lazy",
            "did_change",
            "C:\\tmp\\plain.txt",
            dir.path(),
        );
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["tier_a_synced"], false);
        assert_eq!(v["lsp_notified"], false);
        assert_eq!(crate::ui::frame_bench::m6_take_ape_text_reads(), 0);
    }
}
