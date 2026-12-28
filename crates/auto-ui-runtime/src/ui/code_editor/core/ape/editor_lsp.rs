//! AutoEdit external service policy. A document binding never grants permission.
//! A worker owns all stdio and a watchdog can interrupt it even before initialize
//! returns. The UI only enqueues snapshots and polls matching one-shot replies.
use super::super::{ape_parser, normalize_payload_key, rope::RopeSnapshot, CODE_EDITORS};
use super::{
    select_editor_view_package, Catalog, CodeEditorCore, PackageStore, DEFAULT_LSP_ALLOWLIST,
};
use auto_ape::{DocumentEventKind, LspPosition, LspServerSpec, ManagedLspProcess};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const IO_LIMIT: Duration = Duration::from_secs(3);
const QUEUE_LIMIT: usize = 16;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Scope {
    workspace: PathBuf,
    language: String,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Binding {
    scope: Scope,
    path: PathBuf,
}

pub(super) fn language(id: &str) -> &str {
    match id {
        "ape:.at" | "ape:.au" | "ape:.autoconfig" | "auto" | "autoui" | "autoconfig" => "auto",
        "ape:.py" | "ape:.pyi" => "python",
        "ape:.rs" => "rust",
        "ape:.ts" | "ape:.tsx" => "typescript",
        "ape:.js" | "ape:.jsx" => "javascript",
        _ => super::autoedit::bundle_language(id).unwrap_or(id),
    }
}

fn absolute(path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    path.canonicalize().ok().or_else(|| {
        // Unsaved file, but its parent must already exist.
        let parent = path.parent()?;
        let parent = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        Some(parent.canonicalize().ok()?.join(path.file_name()?))
    })
}

impl Binding {
    fn matches(&self, path: &str) -> bool {
        if path.is_empty() {
            return false;
        }
        absolute(&self.scope.workspace.join(path)).as_ref() == Some(&self.path)
    }

    fn new(workspace: &str, lang: &str, path: &str) -> Result<Self, String> {
        let root = if workspace.is_empty() {
            None
        } else {
            Some(
                absolute(Path::new(workspace))
                    .filter(|p| p.is_dir())
                    .ok_or("invalid workspace")?,
            )
        };
        let file = Path::new(path);
        if file.as_os_str().is_empty() {
            return Err("empty document path".into());
        }
        let resolved = root
            .as_ref()
            .map_or_else(|| file.to_owned(), |root| root.join(file));
        let path = absolute(&resolved).ok_or("invalid document path")?;
        // A standalone file opened from a launcher belongs to its own parent.
        // Never inherit a grant for the launcher or another project.
        let workspace = root
            .filter(|r| path.starts_with(r) && path != *r)
            .unwrap_or(path.parent().ok_or("missing workspace")?.to_owned());
        Ok(Self {
            scope: Scope {
                workspace,
                language: language(lang).to_owned(),
            },
            path,
        })
    }
}

#[derive(Clone)]
struct Provider {
    id: String,
    generation: u64,
    spec: LspServerSpec,
    permissions: BTreeSet<String>,
}

impl Provider {
    fn get(store: &PackageStore, catalog: &Catalog, id: &str) -> Result<Self, String> {
        let (pkg, contribution, generation) =
            select_editor_view_package(catalog, auto_ape::LANG_LSP_POINT, id)
                .ok_or("no installed language.lsp/v1 provider")?;
        let bytes = store
            .read_contribution_payload(&pkg, &contribution)
            .map_err(|e| e.to_string())?;
        let spec: LspServerSpec = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if spec.language != id {
            return Err("LSP language mismatch".into());
        }
        let permissions = catalog
            .granted_permissions(pkg.id())
            .ok_or("LSP permission denied")?
            .clone();
        auto_ape::validate_lsp_server_spec(&spec, Some(&permissions), Some(DEFAULT_LSP_ALLOWLIST))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            id: pkg.id().to_string(),
            generation,
            spec,
            permissions,
        })
    }

    fn active(&self, catalog: &Catalog) -> bool {
        catalog
            .summaries()
            .iter()
            .any(|p| p.id == self.id && p.authorized && p.generation == self.generation)
            && catalog
                .granted_permissions(&self.id)
                .is_some_and(|p| p.contains(auto_ape::CAP_PROCESS_LSP))
    }
}

#[derive(Default)]
struct Registry {
    docs: HashMap<String, Binding>,
    sessions: HashMap<Scope, Session>,
}

fn registry() -> &'static Mutex<Registry> {
    static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}

impl Registry {
    fn retire(&mut self, catalog: &Catalog) {
        self.sessions.retain(|_, s| s.provider.active(catalog));
    }

    fn remove_doc(&mut self, key: &str) {
        if let Some(doc) = self.docs.remove(key) {
            if let Some(session) = self.sessions.get_mut(&doc.scope) {
                session.pending.retain(|(name, _), _| name != key);
                session.event(&doc.path, DocumentEventKind::DidClose, 0, 0, None);
            }
            ape_parser::forget_workspace_document(
                &doc.scope.workspace,
                &auto_ape::path_to_file_uri(&doc.path),
            );
        }
    }

    fn bind(&mut self, key: String, doc: Binding) {
        if self.docs.get(&key) != Some(&doc) {
            self.remove_doc(&key);
            self.docs.insert(key, doc);
        }
    }

    fn status(&self, scope: &Scope) -> Value {
        if let Some(session) = self.sessions.get(scope) {
            let state = session.state.lock().unwrap();
            return json!({"ok": state.error.is_empty(), "enabled": state.error.is_empty(),
                "phase": state.phase, "pid": state.pid, "err": state.error,
                "plugin_id":session.provider.id, "generation":session.provider.generation,
                "workspace":scope.workspace, "language":scope.language});
        }
        json!({"ok":true,"phase":"off","pid":0,"enabled":false,"err":""})
    }
}

pub(super) fn action(req: &Value, store: &PackageStore, catalog: &Catalog) -> Value {
    let field = |k: &str| req[k].as_str().unwrap_or_default();
    let key = normalize_payload_key(field("key"));
    let op = field("op");
    let mut reg = registry().lock().unwrap();
    reg.retire(catalog);
    let result = (|| -> Result<Value, String> {
        if field("key").is_empty() {
            return Err("missing editor key".into());
        }
        if op == "unbind" {
            reg.remove_doc(&key);
            return Ok(json!({"ok":true,"enabled":false,"phase":"off","pid":0,"err":""}));
        }
        let doc = if field("path").is_empty() && op != "bind" {
            reg.docs.get(&key).cloned().ok_or("unbound document")?
        } else {
            Binding::new(field("workspace"), field("language"), field("path"))?
        };
        let scope = doc.scope.clone();
        match op {
            "bind" => reg.bind(key.clone(), doc),
            "enable" => {
                if !reg.sessions.contains_key(&scope)
                    && reg.sessions.len() >= auto_ape::MAX_MANAGED_LSP_SESSIONS
                {
                    return Err("LSP session limit".into());
                }
                let provider = Provider::get(store, catalog, &scope.language)?;
                reg.bind(key.clone(), doc);
                if reg
                    .sessions
                    .get(&scope)
                    .is_none_or(|s| !s.state.lock().unwrap().error.is_empty())
                {
                    reg.sessions.insert(scope.clone(), Session::new(provider));
                }
            }
            "disable" => {
                reg.sessions.remove(&scope);
            }
            "status" => {}
            _ => return Err("unknown LSP operation".into()),
        }
        Ok(reg.status(&scope))
    })();
    result.unwrap_or_else(|error| {
        if op == "bind" {
            reg.remove_doc(&key);
        }
        json!({"ok":false,"enabled":false,"pid":0,"phase":"off","err":error})
    })
}

pub(super) fn reconcile(catalog: &Catalog) {
    registry().lock().unwrap().retire(catalog);
}

pub(super) fn forget(key: &str) {
    registry()
        .lock()
        .unwrap()
        .remove_doc(&normalize_payload_key(key));
}

pub(super) fn document_path(key: &str, path: &str) -> String {
    if path.is_empty() || path.starts_with("file://") {
        return path.to_owned();
    }
    let reg = registry().lock().unwrap();
    let resolved = reg
        .docs
        .get(&normalize_payload_key(key))
        .filter(|doc| doc.matches(path))
        .map(|doc| doc.path.clone())
        .or_else(|| absolute(Path::new(path)));
    resolved.map_or_else(|| path.to_owned(), |s| s.to_string_lossy().into_owned())
}

pub(super) fn workspace(key: &str, path: &str) -> PathBuf {
    let file = Path::new(path);
    let reg = registry().lock().unwrap();
    if let Some(doc) = reg.docs.get(&normalize_payload_key(key)) {
        if doc.matches(path) {
            return doc.scope.workspace.clone();
        }
    }
    // Only use a document parent for unbound local navigation. Never index
    // the launcher directory when a buffer doesn't have a real path.
    absolute(file)
        .and_then(|file| file.parent().map(Path::to_owned))
        .unwrap_or_default()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Query {
    Symbols,
    Navigate(&'static str, usize, usize),
    Format(u32, bool),
}

impl Query {
    fn provider(self) -> &'static str {
        match self {
            Self::Symbols => "documentSymbolProvider",
            Self::Navigate("definition", ..) => "definitionProvider",
            Self::Navigate("references", ..) => "referencesProvider",
            Self::Navigate(..) => "hoverProvider",
            Self::Format(..) => "documentFormattingProvider",
        }
    }
}

struct Job {
    path: PathBuf,
    instance: u64,
    revision: u64,
    snapshot: Option<RopeSnapshot>,
    action: Action,
}

enum Action {
    Request(Query, SyncSender<Value>),
    Event(DocumentEventKind),
}

struct Pending {
    instance: u64,
    revision: u64,
    query: Query,
    response: Receiver<Value>,
}

struct State {
    phase: &'static str,
    pid: u32,
    cancelled: bool,
    deadline: Option<Instant>,
    error: String,
}

impl State {
    fn fail(&mut self, msg: String) {
        if self.error.is_empty() {
            self.error = msg;
        }
        self.phase = "failed";
        self.cancelled = true;
        self.pid = 0;
    }
}

struct Session {
    provider: Provider,
    state: Arc<Mutex<State>>,
    tx: Option<SyncSender<Job>>,
    pending: HashMap<(String, &'static str), Pending>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.state.lock().unwrap().cancelled = true;
    }
}

impl Session {
    fn new(provider: Provider) -> Self {
        Self {
            provider,
            tx: None,
            pending: HashMap::new(),
            state: Arc::new(Mutex::new(State {
                phase: "enabled",
                pid: 0,
                cancelled: false,
                deadline: None,
                error: String::new(),
            })),
        }
    }

    fn start(&mut self, scope: &Scope) -> Result<(), String> {
        if self.tx.is_none() {
            let (tx, rx) = mpsc::sync_channel(QUEUE_LIMIT);
            let state = self.state.clone();
            state.lock().unwrap().phase = "starting";
            let root = scope.workspace.clone();
            let provider = self.provider.clone();
            std::thread::Builder::new()
                .name("autoedit-lsp".into())
                .spawn(move || {
                    if let Err(err) =
                        serve(&state, &root, provider, rx, DEFAULT_LSP_ALLOWLIST, IO_LIMIT)
                    {
                        state.lock().unwrap().fail(err);
                    }
                })
                .map_err(|e| e.to_string())?;
            self.tx = Some(tx);
        }
        Ok(())
    }

    fn poll(
        &mut self,
        key: &str,
        doc: &Binding,
        core: &CodeEditorCore,
        query: Query,
    ) -> Result<Option<Value>, String> {
        let state = self.state.lock().unwrap();
        if state.cancelled {
            return Err(state.error.clone());
        }
        drop(state);
        let revision = core.revision();
        let instance = core.instance_gen();
        let id = (key.to_owned(), query.provider());
        if let Some(pending) = self.pending.get(&id) {
            if pending.instance == instance
                && pending.revision == revision
                && pending.query == query
            {
                let result = match pending.response.try_recv() {
                    Ok(reply) => Ok(Some(reply)),
                    Err(TryRecvError::Empty) => return Ok(None),
                    Err(TryRecvError::Disconnected) => Err("LSP worker disconnected".into()),
                };
                self.pending.remove(&id);
                return result;
            }
            self.pending.remove(&id);
            // A timer retry for an old format operation must not submit a
            // fresh edit against a document the user has changed meanwhile.
            if matches!(query, Query::Format(..)) {
                return Err("stale formatting request".to_owned());
            }
        }
        if self.pending.len() >= QUEUE_LIMIT {
            return Err("LSP queue full".into());
        }
        self.start(&doc.scope)?;
        let (reply, response) = mpsc::sync_channel(1);
        let job = Job {
            path: doc.path.clone(),
            instance,
            revision,
            snapshot: Some(core.doc_snapshot()),
            action: Action::Request(query, reply),
        };
        self.tx
            .as_ref()
            .unwrap()
            .try_send(job)
            .map_err(|e| e.to_string())?;
        self.pending.insert(
            id,
            Pending {
                instance,
                revision,
                query,
                response,
            },
        );
        Ok(None)
    }

    // Never create a process from a document notification.
    fn event(
        &self,
        path: &Path,
        kind: DocumentEventKind,
        instance: u64,
        revision: u64,
        snapshot: Option<RopeSnapshot>,
    ) -> bool {
        self.tx.as_ref().is_some_and(|tx| {
            !self.state.lock().unwrap().cancelled
                && tx
                    .try_send(Job {
                        path: path.to_owned(),
                        instance,
                        revision,
                        snapshot,
                        action: Action::Event(kind),
                    })
                    .is_ok()
        })
    }
}

pub(super) fn event(
    catalog: &Catalog,
    core: &CodeEditorCore,
    key: &str,
    path: &str,
    kind: DocumentEventKind,
) -> bool {
    let mut reg = registry().lock().unwrap();
    reg.retire(catalog);
    let key = normalize_payload_key(key);
    let Some(doc) = reg.docs.get(&key).cloned() else {
        return false;
    };
    if !doc.matches(path) || language(&core.config().lang) != doc.scope.language {
        return false;
    }
    let Some(session) = reg.sessions.get_mut(&doc.scope) else {
        return false;
    };
    if kind != DocumentEventKind::DidClose && !eligible(core) {
        return false;
    }
    // The frontend cancels polling on edits. Retire its old one-shot slots
    // now so a later explicit command cannot consume a prior response.
    if matches!(
        kind,
        DocumentEventKind::DidChange | DocumentEventKind::DidClose
    ) {
        let current = (core.instance_gen(), core.revision());
        session.pending.retain(|(name, _), pending| {
            name != &key
                || (kind != DocumentEventKind::DidClose
                    && (pending.instance, pending.revision) == current)
        });
    }
    session.event(
        &doc.path,
        kind,
        core.instance_gen(),
        core.revision(),
        (kind != DocumentEventKind::DidClose).then(|| core.doc_snapshot()),
    )
}

pub(super) fn eligible(core: &CodeEditorCore) -> bool {
    !core.is_disposed()
        && !core.is_paged()
        && !matches!(core.config().lang.as_str(), "plain" | "")
        && core.doc_snapshot().len_bytes() <= ape_parser::MAX_APG_INCREMENTAL_BYTES
}

// A file may become read-only while a response is in flight. Re-check
// its current permissions on every format poll, including the final one.
pub(super) fn readonly(core: &CodeEditorCore, path: &str) -> bool {
    core.is_readonly() || std::fs::metadata(path).is_ok_and(|m| m.permissions().readonly())
}

/// None: local only. Some(null): pending, render local until the next tick.
/// Every returned payload belongs to this document instance and revision.
pub(super) fn poll(
    catalog: &Catalog,
    core: &CodeEditorCore,
    key: &str,
    path: &str,
    query: Query,
) -> Option<Value> {
    if !eligible(core) {
        return None;
    }
    if matches!(query, Query::Format(..)) && readonly(core, path) {
        let mut reg = registry().lock().unwrap();
        let key = normalize_payload_key(key);
        if let Some(scope) = reg.docs.get(&key).map(|doc| doc.scope.clone()) {
            if let Some(session) = reg.sessions.get_mut(&scope) {
                session.pending.remove(&(key, query.provider()));
            }
        }
        return Some(json!({"ok":false,"err":"readonly"}));
    }
    let mut reg = registry().lock().unwrap();
    reg.retire(catalog);
    let key = normalize_payload_key(key);
    let doc = reg.docs.get(&key)?.clone();
    if !doc.matches(path) || language(&core.config().lang) != doc.scope.language {
        return None;
    }
    let session = reg.sessions.get_mut(&doc.scope)?;
    match session.poll(&key, &doc, core, query) {
        Ok(reply) => Some(reply.unwrap_or(Value::Null)),
        Err(error) => Some(json!({"ok":false,"err":error})),
    }
}

fn serve(
    state: &Arc<Mutex<State>>,
    root: &Path,
    provider: Provider,
    rx: Receiver<Job>,
    allowlist: &[&str],
    limit: Duration,
) -> Result<(), String> {
    if state.lock().unwrap().cancelled {
        return Ok(());
    }
    let mut child = ManagedLspProcess::spawn(
        &provider.spec,
        &provider.permissions,
        Some(allowlist),
        None,
        root,
    )
    .map_err(|e| e.to_string())?;
    let interrupt = child.interrupt_handle();
    {
        let mut state = state.lock().unwrap();
        if state.cancelled {
            return Ok(());
        }
        state.pid = child.pid();
        state.deadline = Some(Instant::now() + limit);
    }
    // Neither the registry nor this state mutex is held while waiting on pipes.
    // One monitor per worker covers initialize, request, notification and idle exits.
    let control = state.clone();
    std::thread::Builder::new()
        .name("autoedit-lsp-monitor".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(25));
            let mut control = control.lock().unwrap();
            if control.deadline.is_some_and(|end| Instant::now() >= end) {
                control.fail("LSP request timed out".into());
            }
            if control.cancelled {
                drop(control);
                interrupt.interrupt();
                return;
            }
            if !interrupt.is_alive() {
                control.fail("LSP exited".into());
                return;
            }
        })
        .map_err(|e| e.to_string())?;
    let response = child
        .initialize(provider.spec.initialization_options)
        .map_err(|e| e.to_string())?;
    let caps = &response["result"]["capabilities"];
    if !caps.is_object() {
        return Err("invalid LSP initialize response".into());
    }
    {
        let mut state = state.lock().unwrap();
        if state.cancelled {
            return Ok(());
        }
        state.deadline = None;
        state.phase = "ready";
    }
    let mut opened = HashMap::<String, (u64, u64)>::new();
    loop {
        let job = match rx.recv_timeout(Duration::from_millis(150)) {
            Ok(job) => job,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if state.lock().unwrap().cancelled {
                    break;
                }
                continue;
            }
        };
        {
            let mut state = state.lock().unwrap();
            if state.cancelled {
                return Ok(());
            }
            state.deadline = Some(Instant::now() + limit);
        }
        let uri = auto_ape::lsp::encoded_file_uri(&job.path);
        if matches!(job.action, Action::Event(DocumentEventKind::DidClose)) {
            if opened.remove(&uri).is_some() {
                child.did_close(&uri).map_err(|e| e.to_string())?;
            }
        } else {
            let snapshot = job.snapshot.ok_or("missing LSP snapshot")?;
            if snapshot.len_bytes() > ape_parser::MAX_APG_INCREMENTAL_BYTES {
                return Err("document exceeds LSP budget".into());
            }
            let text = snapshot.to_string();
            let version = job.revision as i64;
            if opened
                .get(&uri)
                .is_some_and(|(instance, _)| *instance != job.instance)
            {
                child.did_close(&uri).map_err(|e| e.to_string())?;
                opened.remove(&uri);
            }
            match opened.get(&uri) {
                None => child.did_open(&uri, &provider.spec.language, version, &text),
                Some((_, rev)) if job.revision > *rev => child.did_change(&uri, version, &text),
                _ => Ok(()),
            }
            .map_err(|e| e.to_string())?;
            opened.insert(uri.clone(), (job.instance, job.revision));
            match job.action {
                Action::Event(DocumentEventKind::DidSave) => child
                    .did_save(&uri, Some(&text))
                    .map_err(|e| e.to_string())?,
                Action::Event(_) => {}
                Action::Request(query, reply) => {
                    let result = if caps[query.provider()].is_object()
                        || caps[query.provider()] == true
                    {
                        execute(&mut child, &uri, &text, job.revision, query)
                            .unwrap_or_else(|e| json!({"ok":false,"err":e.to_string()}))
                    } else {
                        json!({"ok":false,"err":format!("LSP does not support {}", query.provider())})
                    };
                    if !state.lock().unwrap().cancelled {
                        let _ = reply.try_send(result);
                    }
                }
            }
        }
        state.lock().unwrap().deadline = None;
    }
    Ok(())
}

fn execute(
    child: &mut ManagedLspProcess,
    uri: &str,
    text: &str,
    rev: u64,
    query: Query,
) -> Result<Value, auto_ape::Error> {
    let mut data = json!({"ok":true,"err":"","source":"lsp","revision":rev});
    match query {
        Query::Symbols => {
            let symbols = child.document_symbols(uri)?;
            data["outline"] = json!(auto_ape::project_lsp_symbols_to_outline(text, &symbols));
            data["symbols"] = json!(symbols);
        }
        Query::Navigate(mode, line, col) => {
            let content = text.split('\n').nth(line).ok_or(auto_ape::Error::Result)?;
            let units = content
                .chars()
                .take(col)
                .map(char::len_utf16)
                .sum::<usize>();
            let pos = LspPosition {
                line: line as u32,
                character: units as u32,
            };
            data["mode"] = json!(mode);
            data["locations"] = match mode {
                "definition" => json!(child.definition(uri, pos)?),
                "references" => json!(child.references(uri, pos, true)?),
                "hover" => {
                    let response = child.request(
                        "textDocument/hover",
                        json!({"textDocument":{"uri":uri},"position":pos}),
                    )?;
                    let content = &response["result"]["contents"];
                    let line = |item: &Value| {
                        item.as_str()
                            .or_else(|| item["value"].as_str())
                            .unwrap_or_default()
                            .to_owned()
                    };
                    let summary = match content.as_array() {
                        Some(parts) => parts.iter().map(line).collect::<Vec<_>>().join("\n"),
                        None => line(content),
                    };
                    data["hover"] = json!({"signature": summary});
                    json!([])
                }
                _ => return Err(auto_ape::Error::Result),
            };
        }
        Query::Format(size, spaces) => {
            let edits = child.formatting(uri, size.max(1), spaces, text, rev)?;
            data["edits"] = json!(edits.edits);
        }
    }
    Ok(data)
}

pub(super) fn in_memory_snapshot(path: &Path) -> Option<RopeSnapshot> {
    let key = {
        let reg = registry().lock().unwrap();
        reg.docs
            .iter()
            .find_map(|(key, doc)| (doc.path == path).then(|| key.clone()))?
    };
    let core = CODE_EDITORS.lock().unwrap().get(&key)?.clone();
    eligible(&core).then(|| core.doc_snapshot())
}

#[cfg(test)]
mod tests {
    use super::super::super::{rope::Rope, CodeEditorConfig};
    use super::*;
    use auto_ape::{Command, CAP_PROCESS_LSP};
    use std::thread;

    #[test]
    fn plan039_authorization_is_not_enablement() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let package = std::env::var_os("AUTO_EDIT_TEST_LSP_PKG")
            .map(PathBuf::from)
            .expect("prepare autoedit.auto-lang-dev.apepkg and set AUTO_EDIT_TEST_LSP_PKG");
        let pkg_dir = root.join("other_project");
        std::fs::create_dir(&pkg_dir).unwrap();
        let store = PackageStore::for_host(root.join("store"), "autoedit").unwrap();
        let catalog = store.apply(0, Command::Install(&package)).unwrap();
        assert!(catalog
            .granted_permissions("autoedit.auto-lang-dev")
            .unwrap()
            .contains(CAP_PROCESS_LSP));
        let file = root.join("dialog.au");
        let request = |op: &str, workspace: &Path, path: &Path, lang: &str| {
            action(
                &json!({"action":"lsp","op":op,"key":"test-plan039","workspace":workspace,
                "path":path,"language":lang}),
                &store,
                &catalog,
            )
        };
        let check = |op: &str| request(op, root, &file, "ape:.au");
        assert_eq!(check("bind")["enabled"], false);
        let core = CodeEditorCore::new(
            "test-plan039",
            CodeEditorConfig {
                lang: "ape:.au".into(),
                ..Default::default()
            },
            &mut cosmic_text::FontSystem::new(),
        );
        for query in [
            Query::Symbols,
            Query::Navigate("definition", 0, 1),
            Query::Format(4, true),
        ] {
            assert!(poll(
                &catalog,
                &core,
                "test-plan039",
                file.to_str().unwrap(),
                query
            )
            .is_none());
        }
        assert_eq!(check("enable")["phase"], "enabled");
        for event_kind in [
            DocumentEventKind::DidOpen,
            DocumentEventKind::DidChange,
            DocumentEventKind::DidSave,
        ] {
            assert!(!event(
                &catalog,
                &core,
                "test-plan039",
                file.to_str().unwrap(),
                event_kind
            ));
        }
        assert_eq!(check("status")["pid"], 0);
        assert_eq!(request("status", root, &file, "rust")["enabled"], false);
        assert_eq!(
            request("status", &pkg_dir, Path::new("dialog.au"), "auto")["enabled"],
            false
        );
        assert_eq!(
            request("status", &pkg_dir, &file, "auto")["workspace"],
            root.canonicalize().unwrap().to_str().unwrap()
        );
        std::fs::write(&file, "fn helper() {}").unwrap();
        let normal = std::fs::metadata(&file).unwrap().permissions();
        let mut ro = normal.clone();
        ro.set_readonly(true);
        std::fs::set_permissions(&file, ro).unwrap();
        let blocked = poll(
            &catalog,
            &core,
            "test-plan039",
            file.to_str().unwrap(),
            Query::Format(4, true),
        )
        .unwrap();
        std::fs::set_permissions(&file, normal).unwrap();
        assert_eq!(blocked["err"], "readonly");
        assert_eq!(check("status")["pid"], 0);
        assert_eq!(check("disable")["enabled"], false);
        assert_eq!(check("enable")["enabled"], true);
        let revoked = store
            .apply(
                catalog.revision(),
                Command::Revoke("autoedit.auto-lang-dev"),
            )
            .unwrap();
        reconcile(&revoked);
        assert_eq!(check("status")["enabled"], false);
        forget("test-plan039");
    }

    fn mock_provider(mode: &str) -> Provider {
        Provider {
            id: "local.test".into(),
            generation: 1,
            spec: LspServerSpec {
                id: "local.test".into(),
                language: "auto".into(),
                command: if cfg!(windows) { "python" } else { "python3" }.into(),
                args: vec!["-u".into(), "lsp.py".into(), mode.into()],
                binary_sha256: None,
                initialization_options: None,
            },
            permissions: BTreeSet::from([CAP_PROCESS_LSP.to_string()]),
        }
    }

    const SERVER: &str = r#"import json, sys, time
def read():
    length = 0
    for line in sys.stdin.buffer:
        if not line.strip(): break
        if line.lower().startswith(b'content-length:'): length = int(line.split(b':')[1])
    return json.loads(sys.stdin.buffer.read(length))
def send(msg, result):
    data = json.dumps(dict(jsonrpc="2.0",id=msg['id'],result=result)).encode()
    sys.stdout.buffer.write(b'Content-Length: %d\r\n\r\n' % len(data) + data)
    sys.stdout.buffer.flush()
mode = sys.argv[1]
msg = read()
if mode == "init":
    sys.stdout.buffer.write(b"Content-Length: 100\r\n\r\n{")
    sys.stdout.buffer.flush()
    time.sleep(5)
send(msg, {"capabilities":{"definitionProvider":True}})
assert read()["method"] == "initialized"
assert read()["method"] == "textDocument/didOpen"
while True:
    q = read()
    assert q["method"] == "textDocument/definition"
    if mode in ("request", "timeout"): time.sleep(5)
    pos = q["params"]["position"]
    send(q, {"uri":q["params"]["textDocument"]["uri"], "range":{"start":pos,"end":pos}})
"#;

    fn run_worker_case(mode: &'static str) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join("lsp.py"), SERVER).unwrap();
        let provider = mock_provider(mode);
        let mut session = Session::new(provider.clone());
        let (tx, rx) = mpsc::sync_channel(4);
        session.tx = Some(tx.clone());
        let state = session.state.clone();
        let cwd = root.clone();
        let worker = thread::spawn(move || {
            let cmd = provider.spec.command.clone();
            serve(
                &state,
                &cwd,
                provider,
                rx,
                &[&cmd],
                Duration::from_millis(750),
            )
        });
        let request = |query| {
            let (reply, out) = mpsc::sync_channel(1);
            tx.send(Job {
                path: root.join("file.at"),
                instance: 1,
                revision: 5,
                snapshot: Some(Rope::from_str("中😀fn foo").snapshot()),
                action: Action::Request(query, reply),
            })
            .unwrap();
            out
        };
        let nav = Query::Navigate("definition", 0, 2);
        let reply = request(nav);
        if mode == "ok" {
            let value = reply.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_eq!(value["locations"][0]["range"]["start"]["character"], 3);
            let pid = session.state.lock().unwrap().pid;
            assert_ne!(pid, 0);
            let unsupported = request(Query::Format(4, true))
                .recv_timeout(Duration::from_secs(1))
                .unwrap();
            assert_eq!(unsupported["ok"], false);
            assert_eq!(
                request(nav).recv_timeout(Duration::from_secs(1)).unwrap()["source"],
                "lsp"
            );
            assert_eq!(session.state.lock().unwrap().pid, pid);
        } else if mode == "request" {
            let started = Instant::now();
            while session.state.lock().unwrap().phase != "ready"
                && started.elapsed() < Duration::from_secs(2)
            {
                thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(session.state.lock().unwrap().phase, "ready");
            session.state.lock().unwrap().cancelled = true;
        } else {
            assert!(reply.recv_timeout(Duration::from_secs(2)).is_err());
            assert!(session.state.lock().unwrap().error.contains("timed out"));
        }
        drop(tx);
        drop(session);
        let start = Instant::now();
        while !worker.is_finished() && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(worker.is_finished(), "blocked worker not reaped");
        let result = worker.join().unwrap();
        if mode == "ok" {
            result.unwrap();
        }
    }

    #[test]
    fn plan039_delayed_format_cannot_replace_newer_buffer() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("stale.at");
        let doc = Binding::new(".", "auto", file.to_str().unwrap()).unwrap();
        let mut fonts = cosmic_text::FontSystem::new();
        let core = CodeEditorCore::new(
            "test-plan039-stale",
            CodeEditorConfig {
                lang: "ape:.at".into(),
                ..Default::default()
            },
            &mut fonts,
        );
        let mut session = Session::new(mock_provider("unused"));
        let (tx, rx) = mpsc::sync_channel(4);
        session.tx = Some(tx);
        let format = Query::Format(4, true);
        assert!(session.poll("doc", &doc, &core, format).unwrap().is_none());
        let queued = rx.try_recv().unwrap();
        core.set_text("fn changed() {}", &mut fonts);
        let Action::Request(_, reply) = queued.action else {
            panic!("not a request")
        };
        reply
            .try_send(
                json!({"revision":queued.revision,"edits":[{"start":0,"end":0,"text":"old"}]}),
            )
            .unwrap();
        assert!(session
            .poll("doc", &doc, &core, format)
            .unwrap_err()
            .contains("stale"));
        assert!(
            rx.try_recv().is_err(),
            "must not repeat edits on a new revision"
        );
        assert_eq!(core.text(), "fn changed() {}");
    }

    #[test]
    fn plan039_initialize_partial_frame_times_out() {
        run_worker_case("init");
    }

    #[test]
    fn plan039_blocked_request_times_out() {
        run_worker_case("timeout");
    }

    #[test]
    fn plan039_disable_interrupts_blocked_request() {
        run_worker_case("request");
    }

    #[test]
    fn plan039_worker_reuses_process_and_negotiates_capabilities() {
        run_worker_case("ok");
    }
}
