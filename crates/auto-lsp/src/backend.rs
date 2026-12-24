use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Notify, RwLock};
use tower_lsp_server::jsonrpc::Result;
use tower_lsp_server::ls_types::*;
use tower_lsp_server::{Client, LanguageServer};

use crate::completion;
use crate::goto_def;
use crate::hover_info;
use crate::m4_project::{
    self, CancelFlag, M4Admission, M4Config, M4Error, M4Request, M4Run, M4Selection,
    ProjectSnapshot,
};
use crate::signature_help;
use crate::workspace;

/// Document state stored by the LSP
#[derive(Debug, Clone)]
struct DocumentState {
    content: String,
    version: i32,
    /// PLAN-971 V-08: monotonic content generation, bumped by every applied
    /// content update. A diagnostics result may only be published while the
    /// generations it was computed from are still current.
    generation: u64,
    /// PLAN-289: per-document open epoch, bumped only by didOpen (including a
    /// same-name/same-version reopen) and carried into the M4 request.
    open_epoch: u64,
}

/// Build the V-08 generation list (sorted by URI) of the current documents.
fn generation_snapshot(
    docs: &HashMap<String, DocumentState>,
) -> crate::diagnostics::GenerationSnapshot {
    let mut documents: Vec<(String, u64)> = docs
        .iter()
        .map(|(uri, state)| (uri.clone(), state.generation))
        .collect();
    documents.sort();
    crate::diagnostics::GenerationSnapshot { documents }
}

/// Backend struct implementing the LanguageServer trait
pub struct Backend {
    client: Client,
    documents: Arc<RwLock<HashMap<String, DocumentState>>>,
    /// Debounce handles to prevent excessive parsing
    /// Maps URI to the handle of the scheduled parse task
    debounce_handles: Arc<RwLock<HashMap<String, tokio::task::JoinHandle<()>>>>,
    /// Workspace root directory (detected from initialize params)
    workspace_root: Arc<RwLock<Option<PathBuf>>>,
    /// Filesystem resolver for cross-file module resolution
    resolver: Arc<RwLock<Option<auto_host_runtime::resolver::FilesystemResolver>>>,
    /// PLAN-971 V-08: monotonic counter backing the per-document content
    /// generations.
    generation_counter: Arc<AtomicU64>,
    /// PLAN-289: per-URI open epoch high-water marks (kept across close so a
    /// same-version reopen always advances that document's epoch).
    open_epochs: Arc<RwLock<HashMap<String, u64>>>,
    /// PLAN-289: explicit M4 project-check selection from startup env.
    m4_selection: Arc<M4Selection>,
    /// PLAN-289: single-flight scheduler state (one child process at a time).
    m4_sched: Arc<std::sync::Mutex<M4SchedState>>,
    /// Signalled whenever the M4 worker goes idle (for shutdown).
    m4_idle: Arc<Notify>,
    /// PLAN-289: monotonic request sequence.
    m4_seq: Arc<AtomicU64>,
    /// PLAN-289: gates document mutations against final snapshot validation +
    /// publication, so a check result is never published across a newer edit.
    m4_gate: Arc<RwLock<()>>,
}

#[derive(Debug, Clone)]
struct M4Job {
    seq: u64,
    entry_uri: String,
    request_id: String,
    snapshot: ProjectSnapshot,
}

#[derive(Default)]
struct M4SchedState {
    pending: Option<M4Job>,
    active_cancel: Option<Arc<CancelFlag>>,
    running: bool,
    shutdown: bool,
}

/// Clone implementation for debounced tasks
impl Clone for Backend {
    fn clone(&self) -> Self {
        Self {
            client: self.client.clone(),
            documents: self.documents.clone(),
            debounce_handles: self.debounce_handles.clone(),
            workspace_root: self.workspace_root.clone(),
            resolver: self.resolver.clone(),
            generation_counter: self.generation_counter.clone(),
            open_epochs: self.open_epochs.clone(),
            m4_selection: self.m4_selection.clone(),
            m4_sched: self.m4_sched.clone(),
            m4_idle: self.m4_idle.clone(),
            m4_seq: self.m4_seq.clone(),
            m4_gate: self.m4_gate.clone(),
        }
    }
}

impl Backend {
    /// Create a new Backend instance
    pub fn new(client: Client) -> Self {
        Self {
            client,
            documents: Arc::new(RwLock::new(HashMap::new())),
            debounce_handles: Arc::new(RwLock::new(HashMap::new())),
            workspace_root: Arc::new(RwLock::new(None)),
            resolver: Arc::new(RwLock::new(None)),
            generation_counter: Arc::new(AtomicU64::new(0)),
            open_epochs: Arc::new(RwLock::new(HashMap::new())),
            m4_selection: Arc::new(M4Selection::from_env()),
            m4_sched: Arc::new(std::sync::Mutex::new(M4SchedState::default())),
            m4_idle: Arc::new(Notify::new()),
            m4_seq: Arc::new(AtomicU64::new(0)),
            m4_gate: Arc::new(RwLock::new(())),
        }
    }

    /// Get document content by URI
    async fn get_document(&self, uri: &str) -> Option<String> {
        let docs = self.documents.read().await;
        docs.get(uri).map(|doc| doc.content.clone())
    }

    /// Open (or force-refresh) a document from a `didOpen` notification. A
    /// `didOpen` is authoritative regardless of the versions seen before, so
    /// it always applies and bumps the content generation.
    async fn open_document(&self, uri: String, content: String, version: i32) {
        let _gate = self.m4_gate.write().await;
        let open_epoch = {
            let mut epochs = self.open_epochs.write().await;
            let next = epochs
                .get(&uri)
                .copied()
                .unwrap_or(0)
                .saturating_add(1)
                .max(1);
            epochs.insert(uri.clone(), next);
            next
        };
        let generation = self.generation_counter.fetch_add(1, Ordering::SeqCst) + 1;
        let mut docs = self.documents.write().await;
        docs.insert(
            uri,
            DocumentState {
                content,
                version,
                generation,
                open_epoch,
            },
        );
    }

    /// Update document content from a `didChange` notification. Returns `true`
    /// when the update was applied; an out-of-order (older-version) update is
    /// dropped so a reordered notification can never resurrect old text.
    async fn update_document(&self, uri: String, content: String, version: i32) -> bool {
        let _gate = self.m4_gate.write().await;
        let mut docs = self.documents.write().await;
        let open_epoch = if let Some(existing) = docs.get(&uri) {
            if version < existing.version {
                return false;
            }
            existing.open_epoch
        } else {
            let mut epochs = self.open_epochs.write().await;
            let next = epochs
                .get(&uri)
                .copied()
                .unwrap_or(0)
                .saturating_add(1)
                .max(1);
            epochs.insert(uri.clone(), next);
            next
        };
        let generation = self.generation_counter.fetch_add(1, Ordering::SeqCst) + 1;
        docs.insert(
            uri,
            DocumentState {
                content,
                version,
                generation,
                open_epoch,
            },
        );
        true
    }

    /// Snapshot every open document (content + LSP version + V-08 generation)
    /// under one read lock, sorted by URI for deterministic project ordering.
    async fn snapshot_documents(&self) -> Vec<crate::diagnostics::DocumentSnapshot> {
        let docs = self.documents.read().await;
        let mut snapshot: Vec<crate::diagnostics::DocumentSnapshot> = docs
            .iter()
            .map(|(uri, state)| crate::diagnostics::DocumentSnapshot {
                uri: uri.clone(),
                version: state.version,
                generation: state.generation,
                open_epoch: state.open_epoch,
                content: state.content.clone(),
            })
            .collect();
        snapshot.sort_by(|a, b| a.uri.cmp(&b.uri));
        snapshot
    }

    /// Remove document from cache
    async fn close_document(&self, uri: String) {
        let _gate = self.m4_gate.write().await;
        // Cancel any pending parse task for this URI
        let mut handles = self.debounce_handles.write().await;
        if let Some(handle) = handles.remove(&uri) {
            handle.abort();
        }
        drop(handles); // Release lock before next operation

        let mut docs = self.documents.write().await;
        docs.remove(&uri);
    }

    /// Build workspace state for a document, resolving its imports
    async fn build_workspace_state(
        &self,
        uri: &str,
        content: &str,
    ) -> Option<workspace::WorkspaceState> {
        let resolver = self.resolver.read().await.clone()?;
        let document_path = document_uri_to_path(uri)?;
        Some(workspace::build_workspace_state(
            content,
            &document_path,
            &resolver,
        ))
    }
}

/// `file://` URI → the real filesystem path (PLAN-971 B/T-08): a naive
/// `strip_prefix("file://")` leaves a leading `/` in front of a Windows drive
/// (`/D:/…`), so cross-file resolution never found the imported module on
/// disk. The URL parser's `to_file_path` is the platform-correct conversion
/// (and it keeps working for POSIX paths).
fn document_uri_to_path(uri: &str) -> Option<std::path::PathBuf> {
    if let Ok(url) = url::Url::parse(uri) {
        if let Ok(path) = url.to_file_path() {
            return Some(path);
        }
    }
    let raw = uri.strip_prefix("file://").unwrap_or(uri);
    if raw.is_empty() {
        None
    } else {
        Some(std::path::PathBuf::from(raw))
    }
}

impl LanguageServer for Backend {
    /// Handle initialization request from client.
    ///
    /// `root_uri` is deprecated in favor of `workspace_folders`, but many LSP
    /// clients still populate it, so we keep it as a fallback for workspace
    /// root detection.
    #[allow(deprecated)] // InitializeParams::root_uri
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        self.client
            .log_message(
                MessageType::INFO,
                format!(
                    "AutoLang LSP v{} initializing with workspace: {:?}",
                    env!("CARGO_PKG_VERSION"),
                    params.root_uri
                ),
            )
            .await;

        // Detect workspace root and create resolver.
        // `root_uri` is deprecated in favor of `workspace_folders`, but many
        // LSP clients still populate it, so we keep it as a fallback.
        if let Some(root_uri) = params.root_uri {
            if let Some(root_path) = root_uri.to_file_path() {
                let root_path = root_path.into_owned();
                let mut workspace_root = self.workspace_root.write().await;
                *workspace_root = Some(root_path.clone());
                drop(workspace_root);

                let resolver = workspace::create_resolver(&root_path);
                let mut resolver_lock = self.resolver.write().await;
                *resolver_lock = Some(resolver);
                drop(resolver_lock);

                self.client
                    .log_message(
                        MessageType::INFO,
                        format!("Workspace root set to: {:?}", root_path),
                    )
                    .await;
            }
        }

        Ok(InitializeResult {
            offset_encoding: None,
            capabilities: ServerCapabilities {
                // Define which operations we support
                text_document_sync: Some(TextDocumentSyncCapability::Kind(
                    TextDocumentSyncKind::INCREMENTAL,
                )),
                completion_provider: Some(CompletionOptions {
                    resolve_provider: Some(false),
                    trigger_characters: Some(vec![
                        ":".to_string(),
                        ".".to_string(),
                        "(".to_string(),
                    ]),
                    work_done_progress_options: Default::default(),
                    all_commit_characters: None,
                    completion_item: None,
                }),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                definition_provider: Some(OneOf::Left(true)),
                references_provider: Some(OneOf::Left(true)),
                document_symbol_provider: Some(OneOf::Left(true)),
                workspace_symbol_provider: Some(OneOf::Left(true)),
                rename_provider: Some(OneOf::Left(true)),
                code_action_provider: Some(CodeActionProviderCapability::Simple(true)),
                signature_help_provider: Some(SignatureHelpOptions {
                    trigger_characters: Some(vec!["(".to_string(), ",".to_string()]),
                    retrigger_characters: None,
                    work_done_progress_options: Default::default(),
                }),
                inlay_hint_provider: Some(OneOf::Left(true)),
                // Plan 416 5-B: semantic tokens (full-document, legend locked
                // in semantic_tokens::TOKEN_TYPES).
                semantic_tokens_provider: Some(
                    crate::semantic_tokens::semantic_tokens_options().into(),
                ),
                ..Default::default()
            },
            server_info: Some(ServerInfo {
                name: "auto-lsp".to_string(),
                version: Some(env!("CARGO_PKG_VERSION").to_string()),
            }),
        })
    }

    /// Called after initialization is complete
    async fn initialized(&self, _: InitializedParams) {
        self.client
            .log_message(
                MessageType::INFO,
                format!("AutoLang LSP v{} initialized!", env!("CARGO_PKG_VERSION")),
            )
            .await;
        match &*self.m4_selection {
            M4Selection::Disabled => {}
            M4Selection::Invalid(err) => self.report_m4_error(err).await,
            M4Selection::Enabled(config) => {
                if let Err(err) = config.validate_runtime() {
                    self.report_m4_error(&err).await;
                }
            }
        }
    }

    /// Handle shutdown request
    async fn shutdown(&self) -> Result<()> {
        self.client
            .log_message(
                MessageType::INFO,
                format!("AutoLang LSP v{} shutting down", env!("CARGO_PKG_VERSION")),
            )
            .await;
        if !self.m4_selection.is_disabled() {
            self.shutdown_m4().await;
        }
        Ok(())
    }

    /// Handle document open
    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let uri = params.text_document.uri.to_string();
        let content = params.text_document.text.clone();
        let version = params.text_document.version;

        self.client
            .log_message(MessageType::INFO, format!("Opened document: {}", uri))
            .await;

        self.open_document(uri.clone(), content, version).await;

        // PLAN-971 T-08 default path publishes immediately; PLAN-289 explicit
        // M4 selection runs through the single-flight scheduler.
        self.trigger_diagnostics(&uri).await;
    }

    /// Handle document change
    ///
    /// **Performance Fix**: Debounce parsing to avoid excessive CPU usage (10%+ → <1%)
    /// Only parses 150ms after the last change, not on every keystroke
    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        let uri = params.text_document.uri.to_string();
        let version = params.text_document.version;

        // Apply changes
        // Check if this is a full document update or incremental changes
        let current_content = self.get_document(&uri).await.unwrap_or_default();
        let new_content = if let Some(first_change) = params.content_changes.first() {
            // If the first change has no range, it's a full document update
            if first_change.range.is_none() {
                first_change.text.clone()
            } else {
                // Apply incremental changes to the existing content
                let mut content = current_content;
                for change in &params.content_changes {
                    if let Some(range) = change.range {
                        // Apply the change to the content
                        content = apply_text_change(&content, &change.text, range);
                    }
                }
                content
            }
        } else {
            current_content
        };

        if !self
            .update_document(uri.clone(), new_content.clone(), version)
            .await
        {
            // PLAN-971 V-08: an out-of-order (older-version) change is
            // dropped — it must not resurrect old text or old diagnostics.
            self.client
                .log_message(
                    MessageType::LOG,
                    format!(
                        "Ignoring out-of-order didChange for {} (version {})",
                        uri, version
                    ),
                )
                .await;
            return;
        }

        // **Debouncing**: Cancel any existing parse task for this URI
        {
            let mut handles = self.debounce_handles.write().await;
            if let Some(old_handle) = handles.remove(&uri) {
                old_handle.abort();
            }
        }

        if self.m4_selection.is_disabled() {
            // Clone necessary data for the spawned task
            let uri_clone = uri.clone();
            let backend = self.clone(); // Clone backend to use in spawned task

            // Spawn a new debounced parse task
            let handle = tokio::spawn(async move {
                // Wait for debounce delay (150ms)
                tokio::time::sleep(Duration::from_millis(150)).await;

                // Parse and publish diagnostics
                backend.publish_diagnostics_for_uri(&uri_clone).await;

                // Remove handle from map after completion
                let mut handles = backend.debounce_handles.write().await;
                handles.remove(&uri_clone);
            });

            // Store the handle
            let mut handles = self.debounce_handles.write().await;
            handles.insert(uri, handle);
        } else {
            self.trigger_diagnostics(&uri).await;
        }
    }

    /// Handle document close
    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        let uri = params.text_document.uri.to_string();

        self.client
            .log_message(MessageType::INFO, format!("Closed document: {}", uri))
            .await;

        self.close_document(uri).await;
        if !self.m4_selection.is_disabled() {
            self.m4_cancel_pending();
        }
    }

    /// Provide code completion
    async fn completion(&self, params: CompletionParams) -> Result<Option<CompletionResponse>> {
        let uri = params.text_document_position.text_document.uri.to_string();

        let position = params.text_document_position.position;

        // Get document content
        if let Some(content) = self.get_document(&uri).await {
            // Extract trigger character if available
            let trigger_char = params.context.as_ref().and_then(|ctx| {
                ctx.trigger_character
                    .as_ref()
                    .and_then(|s| s.chars().next())
            });

            // Try workspace-aware completion first (includes cross-file symbols)
            if let Some(ws_state) = self.build_workspace_state(&uri, &content).await {
                let items = completion::complete_workspace(
                    &content,
                    position,
                    &uri,
                    trigger_char,
                    &ws_state,
                );
                return Ok(Some(CompletionResponse::Array(items)));
            }

            // Fall back to single-file completion
            let items = completion::complete(&content, position, &uri, trigger_char);
            Ok(Some(CompletionResponse::Array(items)))
        } else {
            // No content available, return empty completion
            Ok(Some(CompletionResponse::Array(vec![])))
        }
    }

    /// Provide hover information
    async fn hover(&self, params: HoverParams) -> Result<Option<Hover>> {
        let uri = params
            .text_document_position_params
            .text_document
            .uri
            .to_string();
        let position = params.text_document_position_params.position;

        // Get document content
        let content = match self.get_document(&uri).await {
            Some(content) => content,
            None => return Ok(None),
        };

        // Try workspace-aware hover first (includes imported symbols)
        if let Some(ws_state) = self.build_workspace_state(&uri, &content).await {
            if let Some(result) = hover_info::hover_workspace(&content, position, &uri, &ws_state) {
                return Ok(Some(result));
            }
        }

        // Fall back to single-file hover
        Ok(hover_info::hover(&content, position, &uri))
    }

    /// Provide signature help
    async fn signature_help(&self, params: SignatureHelpParams) -> Result<Option<SignatureHelp>> {
        let uri = params
            .text_document_position_params
            .text_document
            .uri
            .to_string();
        let position = params.text_document_position_params.position;

        let content = match self.get_document(&uri).await {
            Some(content) => content,
            None => return Ok(None),
        };

        // Try workspace-aware signature help first
        if let Some(ws_state) = self.build_workspace_state(&uri, &content).await {
            if let Some(result) =
                signature_help::get_signature_help_workspace(&content, position, &ws_state)
            {
                return Ok(Some(result));
            }
        }

        // Fall back to single-file signature help
        Ok(signature_help::get_signature_help(&content, position))
    }

    /// Go to definition
    async fn goto_definition(
        &self,
        params: GotoDefinitionParams,
    ) -> Result<Option<GotoDefinitionResponse>> {
        let uri = params
            .text_document_position_params
            .text_document
            .uri
            .to_string();
        let position = params.text_document_position_params.position;

        // Get document content
        let content = match self.get_document(&uri).await {
            Some(content) => content,
            None => return Ok(None),
        };

        // Try workspace-aware goto-definition first
        if let Some(ws_state) = self.build_workspace_state(&uri, &content).await {
            if let Some(result) =
                goto_def::find_definition_workspace(&content, position, &uri, &ws_state)
            {
                return Ok(Some(result));
            }
        }

        // Fall back to single-file goto-definition
        Ok(goto_def::find_definition(&content, position, &uri))
    }

    /// Find references
    async fn references(&self, params: ReferenceParams) -> Result<Option<Vec<Location>>> {
        let uri = params.text_document_position.text_document.uri.to_string();
        let position = params.text_document_position.position;

        let content = match self.get_document(&uri).await {
            Some(content) => content,
            None => return Ok(None),
        };

        // Get the word at the cursor position
        let lines: Vec<&str> = content.lines().collect();
        let line = match lines.get(position.line as usize) {
            Some(l) => l,
            None => return Ok(None),
        };
        let word = match get_word_at_position(
            line,
            crate::position::utf16_to_byte_offset(line, position.character),
        ) {
            Some(w) => w,
            None => return Ok(None),
        };

        let mut locations = Vec::new();

        // Search workspace for definitions of this symbol
        if let Some(ws_state) = self.build_workspace_state(&uri, &content).await {
            let db = &ws_state.db;
            for frag_id in db.all_fragment_ids() {
                if let Some(meta) = db.get_fragment_meta(&frag_id) {
                    if meta.name.as_str() == word {
                        let file_path = db
                            .get_file_path(meta.file_id)
                            .map(|p| p.to_string())
                            .unwrap_or_else(|| uri.clone());

                        let target_uri: Uri = if file_path.starts_with("file://") {
                            file_path.parse().unwrap_or_else(|_| uri.parse().unwrap())
                        } else {
                            format!("file://{}", file_path)
                                .parse()
                                .unwrap_or_else(|_| uri.parse().unwrap())
                        };

                        locations.push(Location {
                            uri: target_uri,
                            range: Range {
                                start: Position {
                                    line: meta.span.line.saturating_sub(1) as u32,
                                    character: meta.span.column.saturating_sub(1) as u32,
                                },
                                end: Position {
                                    line: meta.span.line.saturating_sub(1) as u32,
                                    character: meta.span.column.saturating_sub(1) as u32,
                                },
                            },
                        });
                    }
                }
            }
        }

        // Also find all occurrences in the current file by simple text search
        for (line_num, line_str) in content.lines().enumerate() {
            for (offset, _) in line_str.match_indices(&word) {
                // Skip if this is the definition (already added above)
                let is_definition = locations.iter().any(|loc| {
                    loc.uri.to_string() == uri && loc.range.start.line == line_num as u32
                });
                if !is_definition {
                    locations.push(Location {
                        uri: uri.parse().unwrap(),
                        range: Range {
                            start: Position {
                                line: line_num as u32,
                                character: offset as u32,
                            },
                            end: Position {
                                line: line_num as u32,
                                character: (offset + word.len()) as u32,
                            },
                        },
                    });
                }
            }
        }

        if locations.is_empty() {
            Ok(None)
        } else {
            Ok(Some(locations))
        }
    }

    /// Document symbols (outline view)
    async fn document_symbol(
        &self,
        params: DocumentSymbolParams,
    ) -> Result<Option<DocumentSymbolResponse>> {
        let uri = params.text_document.uri.to_string();

        // Get document content
        let content = match self.get_document(&uri).await {
            Some(content) => content,
            None => return Ok(None),
        };

        let symbols = extract_document_symbols(&content);

        if symbols.is_empty() {
            Ok(None)
        } else {
            Ok(Some(DocumentSymbolResponse::Nested(symbols)))
        }
    }

    /// Workspace symbols (search across project)
    async fn symbol(
        &self,
        params: WorkspaceSymbolParams,
    ) -> Result<Option<WorkspaceSymbolResponse>> {
        self.client
            .log_message(
                MessageType::LOG,
                format!("Workspace symbols requested: {:?}", params.query),
            )
            .await;

        let query = params.query.to_lowercase();
        let mut symbols = Vec::new();

        // Search across all open documents
        let docs = self.documents.read().await;
        for (uri, doc) in docs.iter() {
            if let Some(ws_state) = self.build_workspace_state(uri, &doc.content).await {
                let db = &ws_state.db;
                for frag_id in db.all_fragment_ids() {
                    if let Some(meta) = db.get_fragment_meta(&frag_id) {
                        let name = meta.name.as_str();
                        if query.is_empty() || name.to_lowercase().contains(&query) {
                            let kind = match meta.kind {
                                crate::index::FragKind::Function => SymbolKind::FUNCTION,
                                crate::index::FragKind::Struct => SymbolKind::STRUCT,
                                crate::index::FragKind::Enum => SymbolKind::ENUM,
                                crate::index::FragKind::Const => SymbolKind::CONSTANT,
                                crate::index::FragKind::Spec => SymbolKind::INTERFACE,
                                crate::index::FragKind::Impl => SymbolKind::METHOD,
                            };

                            let file_path = db
                                .get_file_path(meta.file_id)
                                .map(|p| p.to_string())
                                .unwrap_or_else(|| uri.clone());

                            let target_uri = if file_path.starts_with("file://") {
                                file_path.parse().unwrap_or_else(|_| uri.parse().unwrap())
                            } else {
                                format!("file://{}", file_path)
                                    .parse()
                                    .unwrap_or_else(|_| uri.parse().unwrap())
                            };

                            symbols.push(WorkspaceSymbol {
                                name: name.to_string(),
                                kind,
                                location: OneOf::Left(Location {
                                    uri: target_uri,
                                    range: Range {
                                        start: Position {
                                            line: meta.span.line.saturating_sub(1) as u32,
                                            character: meta.span.column.saturating_sub(1) as u32,
                                        },
                                        end: Position {
                                            line: meta.span.line.saturating_sub(1) as u32,
                                            character: meta.span.column.saturating_sub(1) as u32,
                                        },
                                    },
                                }),
                                container_name: None,
                                data: None,
                                tags: None,
                            });
                        }
                    }
                }
            }
        }
        drop(docs);

        if symbols.is_empty() {
            Ok(None)
        } else {
            Ok(Some(WorkspaceSymbolResponse::Nested(symbols)))
        }
    }

    /// Rename symbol
    async fn rename(&self, params: RenameParams) -> Result<Option<WorkspaceEdit>> {
        let uri = params.text_document_position.text_document.uri.to_string();
        let position = params.text_document_position.position;
        let new_name = params.new_name;

        let content = match self.get_document(&uri).await {
            Some(content) => content,
            None => return Ok(None),
        };

        // Get the word at the cursor position
        let lines: Vec<&str> = content.lines().collect();
        let line = match lines.get(position.line as usize) {
            Some(l) => l,
            None => return Ok(None),
        };
        let word = match get_word_at_position(
            line,
            crate::position::utf16_to_byte_offset(line, position.character),
        ) {
            Some(w) => w,
            None => return Ok(None),
        };

        // Build text edits for all occurrences in the current file
        let mut text_edits = Vec::new();
        for (line_num, line_str) in content.lines().enumerate() {
            for (offset, _) in line_str.match_indices(&word) {
                text_edits.push(TextEdit {
                    range: Range {
                        start: Position {
                            line: line_num as u32,
                            character: offset as u32,
                        },
                        end: Position {
                            line: line_num as u32,
                            character: (offset + word.len()) as u32,
                        },
                    },
                    new_text: new_name.clone(),
                });
            }
        }

        if text_edits.is_empty() {
            Ok(None)
        } else {
            let mut changes = std::collections::HashMap::new();
            changes.insert(uri.parse().unwrap(), text_edits);
            Ok(Some(WorkspaceEdit {
                changes: Some(changes),
                document_changes: None,
                change_annotations: None,
            }))
        }
    }

    /// Code actions (quick fixes)
    async fn code_action(&self, params: CodeActionParams) -> Result<Option<CodeActionResponse>> {
        let uri = params.text_document.uri.to_string();
        let range = params.range;

        let content = match self.get_document(&uri).await {
            Some(content) => content,
            None => return Ok(None),
        };

        let mut actions = Vec::new();

        // Build workspace state for auto-import suggestions
        if let Some(ws_state) = self.build_workspace_state(&uri, &content).await {
            if let Ok(store) = ws_state.type_store.read() {
                // Get the word at the start of the range
                let lines: Vec<&str> = content.lines().collect();
                if let Some(line) = lines.get(range.start.line as usize) {
                    if let Some(word) = get_word_at_position(line, range.start.character as usize) {
                        // Check if the word exists in workspace TypeStore
                        if store.lookup_fn_decl_str(&word).is_some()
                            || store.lookup_type_decl_str(&word).is_some()
                            || store.lookup_spec_decl_str(&word).is_some()
                        {
                            // Suggest auto-import
                            actions.push(CodeActionOrCommand::CodeAction(CodeAction {
                                title: format!("Auto-import '{}'", word),
                                kind: Some(CodeActionKind::QUICKFIX),
                                diagnostics: None,
                                edit: Some(WorkspaceEdit {
                                    changes: Some({
                                        let mut changes = std::collections::HashMap::new();
                                        changes.insert(
                                            uri.parse().unwrap(),
                                            vec![TextEdit {
                                                range: Range {
                                                    start: Position {
                                                        line: 0,
                                                        character: 0,
                                                    },
                                                    end: Position {
                                                        line: 0,
                                                        character: 0,
                                                    },
                                                },
                                                new_text: format!("use {}\n", word),
                                            }],
                                        );
                                        changes
                                    }),
                                    document_changes: None,
                                    change_annotations: None,
                                }),
                                command: None,
                                is_preferred: Some(false),
                                disabled: None,
                                data: None,
                            }));
                        }
                    }
                }
            }
        }

        if actions.is_empty() {
            Ok(None)
        } else {
            Ok(Some(actions))
        }
    }

    /// Provide inlay hints for a range
    async fn inlay_hint(&self, params: InlayHintParams) -> Result<Option<Vec<InlayHint>>> {
        let uri = params.text_document.uri.to_string();
        let range = params.range;

        let content = match self.get_document(&uri).await {
            Some(content) => content,
            None => return Ok(None),
        };

        let hints = crate::inlay_hints::get_inlay_hints(&content, &range);

        if hints.is_empty() {
            Ok(None)
        } else {
            Ok(Some(hints))
        }
    }

    /// Plan 416 5-B: full-document semantic tokens.
    async fn semantic_tokens_full(
        &self,
        params: SemanticTokensParams,
    ) -> Result<Option<SemanticTokensResult>> {
        let uri = params.text_document.uri.to_string();
        let content = match self.get_document(&uri).await {
            Some(content) => content,
            None => return Ok(None),
        };
        let data = crate::semantic_tokens::semantic_tokens_full(&content);
        if data.is_empty() {
            Ok(None)
        } else {
            Ok(Some(
                SemanticTokens {
                    result_id: None,
                    data,
                }
                .into(),
            ))
        }
    }
}

impl Backend {
    async fn trigger_diagnostics(&self, uri: &str) {
        match &*self.m4_selection {
            M4Selection::Disabled => self.publish_diagnostics_for_uri(uri).await,
            M4Selection::Invalid(err) => {
                self.m4_cancel_pending();
                self.report_m4_error(err).await;
            }
            M4Selection::Enabled(config) => {
                self.schedule_m4_check(config.clone(), uri.to_string())
                    .await
            }
        }
    }

    async fn report_m4_error(&self, err: &M4Error) {
        let message = if err.message.is_empty() {
            format!("m4-project-check: {}", err.code)
        } else {
            format!("m4-project-check: {}: {}", err.code, err.message)
        };
        self.client
            .log_message(MessageType::ERROR, message.clone())
            .await;
        self.client.show_message(MessageType::ERROR, message).await;
    }

    fn m4_cancel_pending(&self) {
        let mut state = self.m4_sched.lock().expect("m4 scheduler lock");
        state.pending = None;
        if let Some(active) = &state.active_cancel {
            active.cancel();
        }
    }

    fn m4_clear_active(&self, cancel: &Arc<CancelFlag>) {
        let mut state = self.m4_sched.lock().expect("m4 scheduler lock");
        if state
            .active_cancel
            .as_ref()
            .is_some_and(|active| Arc::ptr_eq(active, cancel))
        {
            state.active_cancel = None;
        }
    }

    async fn shutdown_m4(&self) {
        {
            let _gate = self.m4_gate.write().await;
            let mut state = self.m4_sched.lock().expect("m4 scheduler lock");
            state.shutdown = true;
            state.pending = None;
            if let Some(active) = &state.active_cancel {
                active.cancel();
            }
        }
        loop {
            let notified = self.m4_idle.notified();
            let running = self.m4_sched.lock().expect("m4 scheduler lock").running;
            if !running {
                break;
            }
            notified.await;
        }
    }

    async fn schedule_m4_check(&self, config: Arc<M4Config>, entry_uri: String) {
        if let Err(err) = config.validate_runtime() {
            self.m4_cancel_pending();
            self.report_m4_error(&err).await;
            return;
        }
        // Reserve the sequence before taking the snapshot: concurrent handlers
        // cannot let an older snapshot acquire a newer sequence and overwrite
        // a pending newer job.
        let seq = self.m4_seq.fetch_add(1, Ordering::SeqCst) + 1;
        let docs = self.snapshot_documents().await;
        let root = self.workspace_root.read().await.clone();
        let snapshot = match ProjectSnapshot::from_documents(
            &docs,
            root.as_deref(),
            &entry_uri,
            &config.config,
            &config.expected_identity,
        ) {
            Ok(snapshot) => snapshot,
            Err(err) => {
                self.m4_cancel_pending();
                self.report_m4_error(&err).await;
                return;
            }
        };
        let job = M4Job {
            seq,
            entry_uri,
            request_id: format!("lsp-{}-{seq}", std::process::id()),
            snapshot,
        };
        let spawn_worker = {
            let mut state = self.m4_sched.lock().expect("m4 scheduler lock");
            if state.shutdown {
                return;
            }
            if let Some(active) = &state.active_cancel {
                active.cancel();
            }
            if state
                .pending
                .as_ref()
                .map_or(true, |pending| seq >= pending.seq)
            {
                state.pending = Some(job);
            }
            if !state.running {
                state.running = true;
                true
            } else {
                false
            }
        };
        if spawn_worker {
            tokio::spawn(self.clone().m4_worker());
        }
    }

    async fn m4_worker(self) {
        loop {
            let job = {
                let mut state = self.m4_sched.lock().expect("m4 scheduler lock");
                if state.shutdown {
                    state.pending = None;
                    state.active_cancel = None;
                    state.running = false;
                    self.m4_idle.notify_one();
                    return;
                }
                match state.pending.take() {
                    Some(job) => job,
                    None => {
                        state.running = false;
                        self.m4_idle.notify_one();
                        return;
                    }
                }
            };
            let cancel = Arc::new(CancelFlag::new());
            let skip_old = {
                let mut state = self.m4_sched.lock().expect("m4 scheduler lock");
                if state.shutdown {
                    state.pending = None;
                    state.active_cancel = None;
                    state.running = false;
                    self.m4_idle.notify_one();
                    return;
                }
                if state.pending.is_some() {
                    true
                } else {
                    state.active_cancel = Some(cancel.clone());
                    false
                }
            };
            if skip_old {
                continue;
            }
            let config = match &*self.m4_selection {
                M4Selection::Enabled(config) => config.clone(),
                _ => {
                    self.m4_clear_active(&cancel);
                    continue;
                }
            };
            if let Err(err) = config.validate_runtime() {
                self.m4_clear_active(&cancel);
                self.report_m4_error(&err).await;
                continue;
            }
            let request = match M4Request::encode(job.request_id.clone(), job.snapshot.clone()) {
                Ok(request) => request,
                Err(err) => {
                    self.m4_clear_active(&cancel);
                    self.report_m4_error(&err).await;
                    continue;
                }
            };

            let live_docs = self.snapshot_documents().await;
            let live_root = self.workspace_root.read().await.clone();
            let live_snapshot = ProjectSnapshot::from_documents(
                &live_docs,
                live_root.as_deref(),
                &job.entry_uri,
                &config.config,
                &config.expected_identity,
            );
            let still_current = matches!(&live_snapshot, Ok(current) if current == &job.snapshot);
            if !still_current || cancel.is_cancelled() {
                self.m4_clear_active(&cancel);
                continue;
            }

            let run = m4_project::execute_tool(&config, &request, cancel.clone()).await;
            match run {
                M4Run::Cancelled => {
                    self.client
                        .log_message(
                            MessageType::LOG,
                            "m4-project-check: request cancelled; previous diagnostics kept",
                        )
                        .await;
                }
                M4Run::Timeout => {
                    self.report_m4_error(&M4Error::new(
                        "m4.tool/timeout",
                        format!(
                            "the project check exceeded {:.0}s",
                            config.timeout.as_secs_f64()
                        ),
                    ))
                    .await;
                }
                M4Run::ConfigInvalid(err) => self.report_m4_error(&err).await,
                M4Run::SpawnFailed(detail) => {
                    self.report_m4_error(&M4Error::new("m4.tool/spawn-failed", detail))
                        .await;
                }
                M4Run::IoFailed(detail) => {
                    self.report_m4_error(&M4Error::new("m4.tool/io-failed", detail))
                        .await;
                }
                M4Run::CleanupFailed(detail) => {
                    self.report_m4_error(&M4Error::new("m4.snapshot/cleanup-failed", detail))
                        .await;
                }
                M4Run::Finished {
                    stdout,
                    stderr,
                    exit,
                    elapsed,
                } => {
                    self.deliver_m4_result(
                        &config,
                        &request,
                        &job.entry_uri,
                        &stdout,
                        exit,
                        elapsed,
                        &cancel,
                        &stderr,
                    )
                    .await;
                }
            }
            self.m4_clear_active(&cancel);
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn deliver_m4_result(
        &self,
        config: &M4Config,
        request: &M4Request,
        entry_uri: &str,
        stdout: &[u8],
        exit: Option<i32>,
        elapsed: Duration,
        cancel: &Arc<CancelFlag>,
        stderr: &str,
    ) {
        // Keep the read gate through final validation and all publications:
        // a document mutation waits for it, so no result can cross a newer
        // edit or a close.
        let _gate = self.m4_gate.read().await;
        let current_docs = self.snapshot_documents().await;
        let current_root = self.workspace_root.read().await.clone();
        let current_snapshot = ProjectSnapshot::from_documents(
            &current_docs,
            current_root.as_deref(),
            entry_uri,
            &config.config,
            &config.expected_identity,
        );
        let actual_identity = config.actual_frontend_identity().ok();
        let admission = m4_project::admit_delivery(
            request,
            stdout,
            exit,
            cancel.is_cancelled(),
            current_snapshot.as_ref().map_err(|err| err),
            actual_identity.as_deref(),
        );

        match admission {
            M4Admission::Applied(applied) => {
                if cancel.is_cancelled() {
                    self.client
                        .log_message(
                            MessageType::LOG,
                            "m4-project-check: delivery cancelled; previous diagnostics kept",
                        )
                        .await;
                    return;
                }
                let mut parsed = Vec::with_capacity(applied.publications.len());
                for publication in applied.publications {
                    match publication.uri.parse::<Uri>() {
                        Ok(uri) => parsed.push((uri, publication)),
                        Err(err) => {
                            self.report_m4_error(&M4Error::new(
                                "m4.payload/invalid-uri",
                                format!("{}: {err}", publication.uri),
                            ))
                            .await;
                            return;
                        }
                    }
                }
                for unlocated in &applied.unlocated {
                    self.client
                        .log_message(
                            MessageType::ERROR,
                            format!(
                                "m4-project-check: unlocated diagnostic {} ({}) in {}: {}",
                                unlocated.code, unlocated.stage, unlocated.file, unlocated.reason
                            ),
                        )
                        .await;
                }
                self.client
                    .log_message(
                        MessageType::LOG,
                        format!(
                            "m4-project-check: applied `{}` for {} publication(s), {} unlocated, {:.1}ms (host elapsed {:.1}ms)",
                            applied.outcome,
                            parsed.len(),
                            applied.unlocated.len(),
                            elapsed.as_secs_f64() * 1000.0,
                            applied.elapsed_ms.unwrap_or(0) as f64
                        ),
                    )
                    .await;
                for (uri, publication) in parsed {
                    self.client
                        .publish_diagnostics(
                            uri,
                            publication.diagnostics,
                            Some(publication.version),
                        )
                        .await;
                }
            }
            M4Admission::Cancelled => {
                self.client
                    .log_message(
                        MessageType::LOG,
                        "m4-project-check: cancelled before publication; previous diagnostics kept",
                    )
                    .await;
            }
            M4Admission::StaleEntry => {
                self.client
                    .log_message(
                        MessageType::LOG,
                        "m4-project-check: stale entry document; result discarded",
                    )
                    .await;
            }
            M4Admission::DocumentsChanged => {
                self.client
                    .log_message(
                        MessageType::LOG,
                        "m4-project-check: open document set/content changed; result discarded",
                    )
                    .await;
            }
            M4Admission::PackageChanged => {
                self.report_m4_error(&M4Error::new(
                    "m4.admission/package-changed",
                    "the result belongs to a different project package",
                ))
                .await;
            }
            M4Admission::ConfigChanged => {
                self.report_m4_error(&M4Error::new(
                    "m4.admission/config-changed",
                    "the result belongs to a different check configuration",
                ))
                .await;
            }
            M4Admission::FrontendChanged => {
                self.report_m4_error(&M4Error::new(
                    "m4.admission/frontend-changed",
                    "the result belongs to a different generated package",
                ))
                .await;
            }
            M4Admission::ToolFailed { status, code } => {
                let detail = if stderr.trim().is_empty() {
                    code
                } else {
                    format!("{code}; stderr: {}", stderr.trim())
                };
                self.report_m4_error(&M4Error::new(format!("m4.tool/{}", status.name()), detail))
                    .await;
            }
            M4Admission::Transport(transport) => {
                self.report_m4_error(&M4Error::new(
                    "m4.transport",
                    format!("{} ({})", transport.code(), stderr.trim()),
                ))
                .await;
            }
            M4Admission::Invalid(detail) => {
                self.report_m4_error(&M4Error::new("m4.payload/invalid", detail))
                    .await;
            }
        }
    }

    /// Publish diagnostics for a document with timeout protection.
    ///
    /// PLAN-971 T-08: the diagnostics backend is the ACE producer's
    /// compile-only project check over the documents this backend currently
    /// tracks. The result is published per document (the producer's module
    /// identity selects the URI and the owning document's text converts its
    /// module-relative byte span), and ONLY while the document set/content it
    /// was computed from is still current (V-08 — stale results are discarded,
    /// never published).
    async fn publish_diagnostics_for_uri(&self, uri: &str) {
        let snapshot = self.snapshot_documents().await;
        if !snapshot.iter().any(|doc| doc.uri == uri) {
            return;
        }

        let entry_uri = uri.to_string();
        let root = self.workspace_root.read().await.clone();
        let task_snapshot = snapshot.clone();

        self.client
            .log_message(
                MessageType::LOG,
                format!(
                    "ACE project check for {} ({} open document(s))",
                    uri,
                    snapshot.len()
                ),
            )
            .await;

        // Compile-only check on the blocking pool, bounded by the same 5s
        // budget the legacy parse used (a hung producer is a named failure,
        // never a silent clean bill).
        let check = tokio::time::timeout(
            tokio::time::Duration::from_secs(5),
            tokio::task::spawn_blocking(move || {
                crate::diagnostics::check_project(&task_snapshot, root.as_deref(), &entry_uri)
            }),
        )
        .await;

        let check = match check {
            Ok(Ok(check)) => check,
            Ok(Err(join_error)) => {
                self.client
                    .log_message(
                        MessageType::ERROR,
                        format!("ACE check task failed for {}: {:?}", uri, join_error),
                    )
                    .await;
                return;
            }
            Err(_) => {
                self.client
                    .log_message(
                        MessageType::ERROR,
                        format!("ACE project check timed out for {}", uri),
                    )
                    .await;
                crate::diagnostics::host_failure_result(
                    &snapshot,
                    &crate::diagnostics::GenerationSnapshot::capture(&snapshot),
                    uri,
                    "ace.check/timeout",
                    "the ACE project check did not complete within 5s",
                )
            }
        };

        // V-08: discard instead of publishing a stale result.
        let current = generation_snapshot(&*self.documents.read().await);
        if !check.snapshot.is_current(&current) {
            self.client
                .log_message(
                    MessageType::LOG,
                    format!(
                        "Discarding stale ACE diagnostics for {} ({}; document set/content changed during the check)",
                        uri, check.outcome
                    ),
                )
                .await;
            return;
        }

        self.client
            .log_message(
                MessageType::LOG,
                format!(
                    "Publishing ACE diagnostics for {} document(s) ({}), engine {}, {:.1}ms",
                    check.publications.len(),
                    check.outcome,
                    check.engine,
                    check.wall_ms
                ),
            )
            .await;

        for publication in check.publications {
            let Ok(uri_parsed) = publication.uri.parse::<Uri>() else {
                self.client
                    .log_message(
                        MessageType::ERROR,
                        format!("Failed to parse URI: {}", publication.uri),
                    )
                    .await;
                continue;
            };
            self.client
                .publish_diagnostics(
                    uri_parsed,
                    publication.diagnostics,
                    Some(publication.version),
                )
                .await;
        }
    }

    /// Publish diagnostics for a document (legacy method - deprecated)
    #[allow(dead_code)]
    async fn publish_diagnostics(&self, uri: &str) {
        self.publish_diagnostics_for_uri(uri).await;
    }
}

/// Extract document symbols from source code using the compiler's Indexer + Database
fn extract_document_symbols(content: &str) -> Vec<DocumentSymbol> {
    use crate::index::Indexer;
    use crate::index::{Database, FragKind};
    use auto_val::AutoStr;

    let mut symbols = Vec::new();

    // Parse the code
    let mut parser = auto_ui_dialect::UiParser::from(content);
    let ast = match parser.parse() {
        Ok(ast) => ast,
        Err(_) => {
            // Even on parse error, try to extract symbols from what we have
            // The parser may have partially populated the AST
            return symbols;
        }
    };

    // Create a Database and index the AST
    let mut db = Database::new();
    let file_id = db.insert_source("document.at", AutoStr::from(content));
    let mut indexer = Indexer::new(&mut db);
    let _ = indexer.index_ast(&ast, file_id);

    // Convert fragments to DocumentSymbols
    for frag_id in db.get_fragments_in_file(file_id) {
        if let Some(meta) = db.get_fragment_meta(&frag_id) {
            let kind = match meta.kind {
                FragKind::Function => SymbolKind::FUNCTION,
                FragKind::Struct => SymbolKind::STRUCT,
                FragKind::Enum => SymbolKind::ENUM,
                FragKind::Const => SymbolKind::CONSTANT,
                FragKind::Spec => SymbolKind::INTERFACE,
                FragKind::Impl => SymbolKind::METHOD,
            };

            let line = meta.span.line.saturating_sub(1) as u32;
            let col = meta.span.column.saturating_sub(1) as u32;

            // Find the line content to determine range
            let lines: Vec<&str> = content.lines().collect();
            let line_len = lines
                .get(line as usize)
                .map(|l| l.len() as u32)
                .unwrap_or(0);

            symbols.push(DocumentSymbol {
                name: meta.name.to_string(),
                detail: Some(format!("{:?}", meta.kind).to_lowercase()),
                kind,
                tags: None,
                #[allow(deprecated)]
                deprecated: None,
                range: Range {
                    start: Position { line, character: 0 },
                    end: Position {
                        line,
                        character: line_len,
                    },
                },
                selection_range: Range {
                    start: Position {
                        line,
                        character: col,
                    },
                    end: Position {
                        line,
                        character: col + meta.name.len() as u32,
                    },
                },
                children: None,
            });
        }
    }

    symbols
}

/// Get the word at the given cursor position
fn get_word_at_position(line: &str, cursor: usize) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();

    if cursor > chars.len() {
        return None;
    }

    // Find the start of the word
    let mut start = cursor;
    while start > 0 && is_identifier_char(chars[start - 1]) {
        start -= 1;
    }

    // Find the end of the word
    let mut end = cursor;
    while end < chars.len() && is_identifier_char(chars[end]) {
        end += 1;
    }

    if start < end {
        Some(chars[start..end].iter().collect())
    } else {
        None
    }
}

/// Check if a character is part of an identifier
fn is_identifier_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Apply a text change to content at the given range
fn apply_text_change(content: &str, new_text: &str, range: Range) -> String {
    let _lines: Vec<&str> = content.lines().collect();

    // Convert LSP position to byte offset
    let start = position_to_offset(content, &range.start);
    let end = position_to_offset(content, &range.end);

    // Build new content
    let mut result = String::new();
    result.push_str(&content[..start]);
    result.push_str(new_text);
    result.push_str(&content[end..]);

    result
}

/// Convert LSP Position to byte offset in the content
fn position_to_offset(content: &str, position: &Position) -> usize {
    let lines: Vec<&str> = content.lines().collect();

    let mut offset = 0;
    // Add all lines before the target line
    for i in 0..position.line as usize {
        if let Some(line) = lines.get(i) {
            offset += line.len();
            // Add newline character (assuming \n)
            offset += 1;
        }
    }

    // Add characters in the target line up to the target character
    if let Some(line) = lines.get(position.line as usize) {
        let char_offset = crate::position::utf16_to_byte_offset(&line, position.character);
        offset += char_offset;
    }

    offset
}
