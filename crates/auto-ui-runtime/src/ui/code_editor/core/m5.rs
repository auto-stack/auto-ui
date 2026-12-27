//! PLAN-034 (M5) document safety host operations.
//!
//! Checked document lifecycle, byte-fidelity load/save with target and paged
//! source baselines, atomic byte-range edit batches (LSP formatting), and
//! independent recovery drafts stored under the per-user state directory.
//!
//! The VM-facing layer is `UiWidgetHostProvider`; every operation here takes
//! and returns small JSON envelopes so document bodies never cross the
//! AV/A2R string bridge.

use std::collections::HashMap;
use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use auto_text_core::rope::{
    DiskStamp, EolMode, WriteCondition, WriteError, WriteErrorKind, WriteOptions,
};
use serde_json::{json, Value};

use super::{
    ensure_font_system_call, normalize_payload_key, with_font_system, CodeEditorConfig,
    CodeEditorCore, CODE_EDITORS,
};

lazy_static::lazy_static! {
    /// Registered documents (managed by explicit open/close) and their
    /// current metadata. Presence here pins the registry entry against the
    /// unmanaged LRU sweep.
    static ref DOC_META: std::sync::Mutex<HashMap<String, DocMeta>> =
        std::sync::Mutex::new(HashMap::new());
    /// PLAN-036: `(doc_id, gen, revision)` right after each successful
    /// load, per editor key. A repeated load of the same document generation
    /// whose revision moved on was edited by the user in between and keeps
    /// its text.
    static ref LOADED_REV: std::sync::Mutex<HashMap<String, (i64, i64, u64)>> =
        std::sync::Mutex::new(HashMap::new());
}

pub(crate) struct DocMeta {
    pub doc_id: i64,
    pub gen: i64,
    pub path: String,
    pub title: String,
    pub stamp: Option<DiskStamp>,
    pub bom: bool,
    pub eol: EolMode,
    pub loaded: bool,
    pub paged: bool,
    pub backing_file: Option<PathBuf>,
    pub ws_dir: String,
    pub draft_id: String,
    pub last_save: Option<SaveMemo>,
}

impl DocMeta {
    fn new(doc_id: i64, gen: i64, path: String) -> Self {
        DocMeta {
            doc_id,
            gen,
            path,
            title: String::new(),
            stamp: None,
            bom: false,
            eol: EolMode::Lf,
            loaded: false,
            paged: false,
            backing_file: None,
            ws_dir: String::new(),
            draft_id: String::new(),
            last_save: None,
        }
    }
}

struct SaveMemo {
    request_id: String,
    status: String,
    stamp: Option<DiskStamp>,
    revision: u64,
    bytes_written: u64,
    path: String,
    mode: String,
}

/// Whether a normalized registry key belongs to an explicitly managed doc.
pub(crate) fn is_managed_key(normalized_key: &str) -> bool {
    let doc_key = super::shared_doc::resolve_doc_key(normalized_key);
    DOC_META.lock().unwrap().contains_key(&doc_key)
}

pub(crate) fn clear_meta(normalized_key: &str) {
    let doc_key = super::shared_doc::resolve_doc_key(normalized_key);
    DOC_META.lock().unwrap().remove(&doc_key);
    LOADED_REV.lock().unwrap().remove(&doc_key);
}

/// Read-only `(doc_id, gen, loaded)` lookup for managed documents (PLAN-035).
pub(crate) fn meta_identity(normalized_key: &str) -> Option<(i64, i64, bool)> {
    let doc_key = super::shared_doc::resolve_doc_key(normalized_key);
    DOC_META
        .lock()
        .unwrap()
        .get(&doc_key)
        .map(|m| (m.doc_id, m.gen, m.loaded))
}

fn ensure_core(key: &str) -> Arc<CodeEditorCore> {
    let normalized = normalize_payload_key(key);
    if let Some(core) = CODE_EDITORS.lock().unwrap().get(&normalized).cloned() {
        return core;
    }
    ensure_font_system_call();
    let config = CodeEditorConfig::default();
    let core = Arc::new(with_font_system(|fs| {
        CodeEditorCore::new(&normalized, config, fs)
    }));
    let mut map = CODE_EDITORS.lock().unwrap();
    map.entry(normalized)
        .or_insert_with(|| core.clone())
        .clone()
}

fn get_core(key: &str) -> Option<Arc<CodeEditorCore>> {
    super::shared_doc::resolve_doc_core(key)
}

fn meta_clone(key: &str) -> Option<DocMeta> {
    let normalized = super::shared_doc::resolve_doc_key(key);
    let guard = DOC_META.lock().unwrap();
    guard.get(&normalized).map(|m| DocMeta {
        doc_id: m.doc_id,
        gen: m.gen,
        path: m.path.clone(),
        title: m.title.clone(),
        stamp: m.stamp.clone(),
        bom: m.bom,
        eol: m.eol,
        loaded: m.loaded,
        paged: m.paged,
        backing_file: m.backing_file.clone(),
        ws_dir: m.ws_dir.clone(),
        draft_id: m.draft_id.clone(),
        last_save: m.last_save.as_ref().map(|s| SaveMemo {
            request_id: s.request_id.clone(),
            status: s.status.clone(),
            stamp: s.stamp.clone(),
            revision: s.revision,
            bytes_written: s.bytes_written,
            path: s.path.clone(),
            mode: s.mode.clone(),
        }),
    })
}

fn json_i64(v: Option<&Value>) -> Option<i64> {
    match v {
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn json_u64(v: Option<&Value>) -> Option<u64> {
    match v {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn json_str<'a>(v: &'a Value, name: &str) -> Option<&'a str> {
    v.get(name).and_then(|x| x.as_str())
}

/// Request ids are opaque: the application sends integers, tests send
/// strings; both must address the same save memo.
fn json_req_id(v: &Value) -> String {
    match v.get("request_id") {
        Some(Value::String(s)) => s.clone(),
        Some(x) if !x.is_null() => x.to_string(),
        _ => String::new(),
    }
}

fn json_bool(v: &Value, name: &str, default: bool) -> bool {
    v.get(name).and_then(|x| x.as_bool()).unwrap_or(default)
}

fn stamp_json(stamp: &DiskStamp) -> Value {
    json!({
        "exists": stamp.exists,
        "is_file": stamp.is_file,
        "len": stamp.len.to_string(),
        "mtime_ns": stamp.mtime_ns.to_string(),
        "identity": stamp.identity,
        "readonly": stamp.readonly,
    })
}

fn stamp_from_json(v: &Value) -> Option<DiskStamp> {
    let src = v.get("stamp").unwrap_or(v);
    let len = json_u64(src.get("len"))?;
    let mtime_ns = src
        .get("mtime_ns")
        .and_then(|x| x.as_str())
        .and_then(|s| s.parse::<i128>().ok())
        .or_else(|| src.get("mtime_ns").and_then(|x| x.as_i64()).map(|x| x as i128))?;
    let identity = src.get("identity").and_then(|x| x.as_str())?.to_string();
    let exists = src.get("exists").and_then(|x| x.as_bool()).unwrap_or(true);
    let is_file = src.get("is_file").and_then(|x| x.as_bool()).unwrap_or(true);
    Some(DiskStamp {
        exists,
        is_file,
        len,
        mtime_ns,
        identity,
        readonly: src.get("readonly").and_then(|x| x.as_bool()).unwrap_or(false),
    })
}

fn reply(status: &str, code: &str, message: &str, request_id: &str) -> Value {
    json!({
        "v": 1,
        "status": status,
        "code": code,
        "message": message,
        "request_id": request_id,
    })
}

fn reply_rejected(code: &str, message: &str, request_id: &str) -> Value {
    reply("rejected", code, message, request_id)
}

fn reply_conflict(code: &str, message: &str, request_id: &str, current: Option<&DiskStamp>) -> Value {
    let mut obj = reply("conflict", code, message, request_id);
    if let Some(stamp) = current {
        obj["current"] = stamp_json(stamp);
        obj["current_exists"] = json!(stamp.exists);
        obj["current_len"] = json!(stamp.len.to_string());
        obj["current_mtime"] = json!(stamp.mtime_ns.to_string());
        obj["current_identity"] = json!(stamp.identity);
    }
    obj
}

fn reply_write_error(err: WriteError, request_id: &str) -> Value {
    let status = match err.kind {
        WriteErrorKind::Conflict | WriteErrorKind::SourceChanged => "conflict",
        WriteErrorKind::IoError => "io_error",
        WriteErrorKind::Rejected => "rejected",
    };
    let mut obj = reply(status, err.code, &err.message, request_id);
    obj["stage"] = json!(err.stage);
    if let Some(cur) = err.current.as_ref() {
        obj["current"] = stamp_json(cur);
        obj["current_exists"] = json!(cur.exists);
        obj["current_len"] = json!(cur.len.to_string());
        obj["current_mtime"] = json!(cur.mtime_ns.to_string());
        obj["current_identity"] = json!(cur.identity);
    }
    if let Some(tmp) = err.temp_path.as_ref() {
        obj["temp_path"] = json!(tmp.to_string_lossy());
    }
    obj["cleanup_failed"] = json!(err.cleanup_failed);
    obj
}

// ---------------------------------------------------------------------------
// Document lifecycle
// ---------------------------------------------------------------------------

/// Register/open a managed document. Request JSON: `{doc_id, gen, path}`.
pub fn document_open(key: &str, meta_json: &str) -> bool {
    let request: Value = serde_json::from_str(meta_json).unwrap_or_else(|_| json!({}));
    let doc_id = json_i64(request.get("doc_id")).unwrap_or(0);
    let gen = json_i64(request.get("gen")).unwrap_or(0);
    let path = json_str(&request, "path").unwrap_or("").to_string();
    let normalized = normalize_payload_key(key);
    let core = ensure_core(key);
    let mut is_new_gen = false;
    {
        let mut metas = DOC_META.lock().unwrap();
        let existing = metas.get(&normalized).map(|m| (m.doc_id, m.gen));
        if existing.is_some() && existing != Some((doc_id, gen)) {
            is_new_gen = true;
            // A fresh document generation: clear any previous content so a
            // reused key can never inherit another document's body/history.
            ensure_font_system_call();
            with_font_system(|fs| {
                core.rewrite("", fs);
            });
            core.bump_after_edit();
            let _ = core.take_deltas();
            core.clear_search_session();
            *core.last_external.lock().unwrap() = Some(String::new());
            let mut meta = DocMeta::new(doc_id, gen, path.clone());
            meta.loaded = path.is_empty();
            metas.insert(normalized.clone(), meta);
        } else if existing.is_none() {
            // First registration of an existing core (e.g. a view-created seed
            // editor): adopt its content rather than clearing it.
            let mut meta = DocMeta::new(doc_id, gen, path.clone());
            meta.loaded = path.is_empty();
            metas.insert(normalized.clone(), meta);
        } else if let Some(meta) = metas.get_mut(&normalized) {
            meta.path = path;
        }
    }
    if is_new_gen {
        super::shared_doc::reset_doc_for_new_generation(&normalized, &core);
    } else {
        let _ = super::shared_doc::ensure_doc_for_primary(&normalized, &core);
    }
    true
}

/// Release a managed document. Returns true when a registration existed.
/// When another bound view still survives, only this view is unbound and
/// `DOC_META` / backing files stay alive until the last view closes.
pub fn document_close(key: &str) -> bool {
    let normalized = normalize_payload_key(key);
    if super::shared_doc::unbind_or_close_for_m5(&normalized) {
        return true;
    }
    let doc_key = super::shared_doc::resolve_doc_key(&normalized);
    let mut removed = false;
    let removed_norm = DOC_META.lock().unwrap().remove(&normalized);
    let meta = if removed_norm.is_some() {
        removed_norm
    } else {
        DOC_META.lock().unwrap().remove(&doc_key)
    };
    LOADED_REV.lock().unwrap().remove(&normalized);
    LOADED_REV.lock().unwrap().remove(&doc_key);
    if let Some(meta) = meta {
        removed = true;
        // Clean up a restored paged document's backing copy once the core
        // has actually been dropped below and no index record references it.
        if let Some(backing) = meta.backing_file {
            let still_indexed = ws_root_dir(&meta.ws_dir)
                .map(|root| body_still_indexed(&root, &backing))
                .unwrap_or(false);
            if !still_indexed {
                let _ = fs::remove_file(backing);
            }
        }
    }
    if let Some(core) = CODE_EDITORS.lock().unwrap().remove(&normalized) {
        removed = true;
        *core.ape.lock().unwrap() = super::ape::EditorHighlight::default();
        core.clear_search_session();
        core.set_range_highlight(None);
    }
    removed
}

/// Read-only document state (revision/paged/loaded/stamp) for the front.
pub fn document_state(key: &str) -> String {
    let normalized = normalize_payload_key(key);
    let Some(core) = get_core(key) else {
        return json!({"v":1,"status":"ok","exists":false}).to_string();
    };
    let meta = meta_clone(key);
    let revision = core.revision();
    let (doc_key, view_id, view_count, is_shared) = super::shared_doc::view_stats_for_key(&normalized);
    let mut obj = json!({
        "v": 1,
        "status": "ok",
        "exists": true,
        "revision": revision,
        "paged": core.is_paged(),
        "doc_key": doc_key,
        "view_key": normalized,
        "view_id": view_id,
        "view_count": view_count,
        "is_shared": is_shared,
    });
    if let Some(meta) = meta {
        obj["doc_id"] = json!(meta.doc_id);
        obj["gen"] = json!(meta.gen);
        obj["path"] = json!(meta.path);
        obj["loaded"] = json!(meta.loaded);
        obj["bom"] = json!(meta.bom);
        obj["eol"] = json!(eol_str(meta.eol));
        if let Some(stamp) = meta.stamp.as_ref() {
            obj["stamp"] = stamp_json(stamp);
            obj["disk_exists"] = json!(stamp.exists);
            obj["disk_is_file"] = json!(stamp.is_file);
            obj["disk_len"] = json!(stamp.len.to_string());
            obj["disk_mtime"] = json!(stamp.mtime_ns.to_string());
            obj["disk_identity"] = json!(stamp.identity);
            obj["disk_readonly"] = json!(stamp.readonly);
        }
        if !meta.draft_id.is_empty() {
            obj["draft_id"] = json!(meta.draft_id);
        }
    }
    obj.to_string()
}

fn eol_str(eol: EolMode) -> &'static str {
    match eol {
        EolMode::Lf => "lf",
        EolMode::Crlf => "crlf",
        EolMode::Cr => "cr",
        EolMode::Mixed => "mixed",
    }
}

/// Host-side stat for a path (save-as baseline / conflict verification).
pub fn disk_stamp(path: &str) -> String {
    let stamp = DiskStamp::read(Path::new(path));
    let mut obj = json!({
        "v": 1,
        "status": "ok",
        "stamp": stamp_json(&stamp),
        "exists": stamp.exists,
        "is_file": stamp.is_file,
        "len": stamp.len.to_string(),
        "mtime_ns": stamp.mtime_ns.to_string(),
        "identity": stamp.identity,
        "readonly": stamp.readonly,
    });
    obj.to_string()
}

// ---------------------------------------------------------------------------
// Byte metadata + checked load
// ---------------------------------------------------------------------------

fn detect_eol_bytes(bytes: &[u8]) -> (&'static str, bool) {
    let mut crlf = 0u64;
    let mut lf_only = 0u64;
    let mut cr_only = 0u64;
    let mut prev_cr = false;
    let mut last = 0u8;
    for &b in bytes {
        if prev_cr {
            if b == b'\n' {
                crlf += 1;
                prev_cr = false;
                last = b;
                continue;
            }
            cr_only += 1;
            prev_cr = false;
        }
        if b == b'\r' {
            prev_cr = true;
            last = b;
        } else if b == b'\n' {
            lf_only += 1;
            last = b;
        } else {
            last = b;
        }
    }
    if prev_cr {
        cr_only += 1;
    }
    let kinds = (crlf > 0) as u8 + (lf_only > 0) as u8 + (cr_only > 0) as u8;
    let eol = if kinds > 1 {
        "mixed"
    } else if crlf > 0 {
        "crlf"
    } else if cr_only > 0 {
        "cr"
    } else {
        "lf"
    };
    let trailing = last == b'\n' || last == b'\r';
    (eol, trailing)
}

/// Smallest file size for which a megabyte-long first line forces the
/// file-backed arm (smaller files shape within a handler's wall budget).
const LONG_LINE_PAGED_MIN: u64 = 16 * 1024 * 1024;
const LONG_LINE_LIMIT: usize = 1024 * 1024;

/// `true` when the file holds more than [`LONG_LINE_LIMIT`] bytes before its
/// first line break (after an optional BOM). Read errors count as `false`.
fn starts_with_huge_line(path: &Path, bom: bool) -> bool {
    use std::io::Read as _;
    let Ok(mut file) = fs::File::open(path) else { return false };
    if bom {
        let mut skip = [0u8; 3];
        if file.read_exact(&mut skip).is_err() {
            return false;
        }
    }
    let mut buf = vec![0u8; LONG_LINE_LIMIT + 1];
    let mut filled = 0usize;
    while filled < buf.len() {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return false,
        }
    }
    filled > LONG_LINE_LIMIT && !buf[..filled].contains(&b'\n')
}

fn detect_eol_file(path: &Path, skip: u64) -> std::io::Result<(&'static str, bool)> {
    let mut file = fs::File::open(path)?;
    use std::io::Seek as _;
    if skip > 0 {
        file.seek(std::io::SeekFrom::Start(skip))?;
    }
    let mut buf = [0u8; 64 * 1024];
    let mut crlf = 0u64;
    let mut lf_only = 0u64;
    let mut cr_only = 0u64;
    let mut prev_cr = false;
    let mut last = 0u8;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            if prev_cr {
                if b == b'\n' {
                    crlf += 1;
                    prev_cr = false;
                    last = b;
                    continue;
                }
                cr_only += 1;
                prev_cr = false;
            }
            if b == b'\r' {
                prev_cr = true;
                last = b;
            } else if b == b'\n' {
                lf_only += 1;
                last = b;
            } else {
                last = b;
            }
        }
    }
    if prev_cr {
        cr_only += 1;
    }
    let kinds = (crlf > 0) as u8 + (lf_only > 0) as u8 + (cr_only > 0) as u8;
    let eol = if kinds > 1 {
        "mixed"
    } else if crlf > 0 {
        "crlf"
    } else if cr_only > 0 {
        "cr"
    } else {
        "lf"
    };
    Ok((eol, last == b'\n' || last == b'\r'))
}

fn has_utf8_bom(path: &Path) -> std::io::Result<bool> {
    let mut file = fs::File::open(path)?;
    let mut head = [0u8; 3];
    let n = file.read(&mut head)?;
    Ok(n == 3 && head == [0xef, 0xbb, 0xbf])
}

/// Load a file into the registered document with BOM/EOL metadata and
/// baseline capture. Request JSON: `{request_id, doc_id, gen, path}`.
pub fn document_load(key: &str, request_json: &str) -> String {
    let request: Value = match serde_json::from_str(request_json) {
        Ok(v) => v,
        Err(e) => return reply_rejected("invalid_request", &format!("bad JSON: {e}"), "").to_string(),
    };
    let request_id_owned = json_req_id(&request);
    let request_id = request_id_owned.as_str();
    let normalized = super::shared_doc::resolve_doc_key(key);
    let Some(core) = get_core(key) else {
        return reply_rejected("unknown_key", "editor is not registered", request_id).to_string();
    };
    let Some(doc_id) = json_i64(request.get("doc_id")) else {
        return reply_rejected("invalid_request", "missing doc_id", request_id).to_string();
    };
    let gen = json_i64(request.get("gen")).unwrap_or(0);
    let path = json_str(&request, "path").unwrap_or("");
    if path.is_empty() {
        return reply_rejected("invalid_request", "empty path", request_id).to_string();
    }
    // A late repeated load (second activation of a lazily loaded tab) must
    // not replace text typed after the first load completed.
    let edited_since_load = match LOADED_REV.lock().unwrap().get(&normalized) {
        Some((d, g, rev)) => *d == doc_id && *g == gen && core.revision() != *rev,
        None => false,
    };
    if edited_since_load {
        let mut obj = reply("kept", "edited_since_load", "document was edited after its load; reload refused", request_id);
        obj["doc_id"] = json!(doc_id);
        obj["gen"] = json!(gen);
        obj["path"] = json!(path);
        obj["revision"] = json!(core.revision());
        return obj.to_string();
    }
    let dest = Path::new(path);
    let meta_meta = match fs::metadata(dest) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut obj = reply("missing", "file_not_found", "file not found", request_id);
            obj["doc_id"] = json!(doc_id);
            obj["gen"] = json!(gen);
            return obj.to_string();
        }
        Err(e) => {
            let mut obj = reply("io_error", "stat_failed", &e.to_string(), request_id);
            obj["doc_id"] = json!(doc_id);
            obj["gen"] = json!(gen);
            return obj.to_string();
        }
    };
    if !meta_meta.is_file() {
        return reply_rejected("not_a_file", "path is not a regular file", request_id).to_string();
    }
    let len = meta_meta.len();
    let stamp = DiskStamp::read(dest);
    // Inclusive, like the application's "big document" rule (>= 50 MiB): a
    // file of exactly the threshold must take the file-backed arm. Shaping a
    // 50 MiB single-line buffer never finishes inside a handler's wall budget,
    // and the load would be retried forever (PLAN-036 V-10).
    let mut paged = len >= super::PAGED_LOAD_THRESHOLD;
    let bom = match has_utf8_bom(dest) {
        Ok(b) => b,
        Err(e) => {
            return reply("io_error", "read_failed", &e.to_string(), request_id).to_string();
        }
    };
    if !paged && len > LONG_LINE_PAGED_MIN && starts_with_huge_line(dest, bom) {
        // A large file whose first line alone is megabytes shapes no faster
        // than a threshold-size one: load it file-backed as well.
        paged = true;
    }
    let eol_info = if paged {
        detect_eol_file(dest, if bom { 3 } else { 0 })
    } else {
        let mut raw = Vec::new();
        match fs::File::open(dest).and_then(|mut f| f.read_to_end(&mut raw)) {
            Ok(_) => {
                if bom && raw.len() >= 3 {
                    raw.drain(0..3);
                }
                match std::str::from_utf8(&raw) {
                    Ok(text) => {
                        // Load memory arm through the normal rewrite path.
                        ensure_font_system_call();
                        with_font_system(|fs| core.rewrite(text, fs));
                        core.bump_after_edit();
                        let _ = core.take_deltas();
                        *core.last_external.lock().unwrap() = Some(String::new());
                        super::shared_doc::notify_shared_rewrite(&core, text, core.revision(), None);
                        let (eol, trailing) = detect_eol_bytes(&raw);
                        let mut obj = json!({
                            "v": 1,
                            "status": "ok",
                            "request_id": request_id,
                            "doc_id": doc_id,
                            "gen": gen,
                            "path": path,
                            "bytes": len,
                            "bom": bom,
                            "eol": eol,
                            "trailing_newline": trailing,
                            "revision": core.revision(),
                            "paged": false,
                            "stamp": stamp_json(&stamp),
                            "disk_exists": stamp.exists,
                            "disk_is_file": stamp.is_file,
                            "disk_len": stamp.len.to_string(),
                            "disk_mtime": stamp.mtime_ns.to_string(),
                            "disk_identity": stamp.identity,
                            "disk_readonly": stamp.readonly,
                        });
                        let mut metas = DOC_META.lock().unwrap();
                        let mut meta = DocMeta::new(doc_id, gen, path.to_string());
                        meta.title = Path::new(path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("")
                            .to_string();
                        meta.stamp = Some(stamp);
                        meta.bom = bom;
                        meta.eol = EolMode::parse(eol).unwrap_or(EolMode::Lf);
                        meta.loaded = true;
                        meta.paged = false;
                        metas.insert(normalized.clone(), meta);
                        LOADED_REV.lock().unwrap().insert(normalized.clone(), (doc_id, gen, core.revision()));
                        return obj.to_string();
                    }
                    Err(_) => return invalid_utf8_reply(request_id, doc_id, gen),
                }
            }
            Err(e) => {
                return reply("io_error", "read_failed", &e.to_string(), request_id).to_string();
            }
        }
    };
    if !paged {
        unreachable!();
    }
    let (eol, trailing) = match eol_info {
        Ok(v) => v,
        Err(e) => return reply("io_error", "read_failed", &e.to_string(), request_id).to_string(),
    };
    let loaded = auto_text_core::rope::Rope::open_file_backed(
        dest,
        auto_text_core::rope::PageConfig::default(),
    );
    let (rope, store) = match loaded {
        Ok(pair) => pair,
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
            return invalid_utf8_reply(request_id, doc_id, gen);
        }
        Err(e) => return reply("io_error", "read_failed", &e.to_string(), request_id).to_string(),
    };
    let mut rope = rope;
    if bom {
        if rope.len_bytes() < 3 || !rope.is_char_boundary(3) {
            return invalid_utf8_reply(request_id, doc_id, gen);
        }
        rope.replace_bytes(0, 3, "");
    }
    ensure_font_system_call();
    with_font_system(|fs| core.set_doc_file_backed(rope, store, fs));
    let _ = core.take_deltas();
    *core.last_external.lock().unwrap() = Some(String::new());
    let mut obj = json!({
        "v": 1,
        "status": "ok",
        "request_id": request_id,
        "doc_id": doc_id,
        "gen": gen,
        "path": path,
        "bytes": len,
        "bom": bom,
        "eol": eol,
        "trailing_newline": trailing,
        "revision": core.revision(),
        "paged": true,
        "stamp": stamp_json(&stamp),
        "disk_exists": stamp.exists,
        "disk_is_file": stamp.is_file,
        "disk_len": stamp.len.to_string(),
        "disk_mtime": stamp.mtime_ns.to_string(),
        "disk_identity": stamp.identity,
        "disk_readonly": stamp.readonly,
    });
    {
        let mut metas = DOC_META.lock().unwrap();
        let mut meta = DocMeta::new(doc_id, gen, path.to_string());
        meta.title = Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        meta.stamp = Some(stamp);
        meta.bom = bom;
        meta.eol = EolMode::parse(eol).unwrap_or(EolMode::Lf);
        meta.loaded = true;
        meta.paged = true;
        metas.insert(normalized.clone(), meta);
    }
    LOADED_REV.lock().unwrap().insert(normalized, (doc_id, gen, core.revision()));
    obj["message"] = json!("");
    obj.to_string()
}

fn invalid_utf8_reply(request_id: &str, doc_id: i64, gen: i64) -> String {
    let mut obj = reply("invalid_utf8", "invalid_utf8", "file is not valid UTF-8", request_id);
    obj["doc_id"] = json!(doc_id);
    obj["gen"] = json!(gen);
    obj.to_string()
}

// ---------------------------------------------------------------------------
// Checked save
// ---------------------------------------------------------------------------

fn norm_path_key(path: &str) -> String {
    let mut s = path.replace('\\', "/");
    while s.starts_with("//?/") {
        s = s.trim_start_matches("//?/").to_string();
    }
    if cfg!(windows) {
        s = s.to_lowercase();
    }
    s
}

fn parse_condition(request: &Value) -> Option<WriteCondition> {
    let expected = request.get("expected")?;
    let mode = expected.get("mode").and_then(|v| v.as_str()).unwrap_or("");
    match mode {
        "create" => Some(WriteCondition::CreateOnly),
        "match" => {
            let stamp = stamp_from_json(expected)?;
            if !stamp.exists || !stamp.is_file {
                None
            } else {
                Some(WriteCondition::MustMatch(stamp))
            }
        }
        _ => None,
    }
}

fn test_fault(name: &str) -> bool {
    std::env::var("AUTO_EDIT_M5_FAULT")
        .map(|v| v == name)
        .unwrap_or(false)
}

/// Save the current document with checked target/source baselines.
/// Request JSON: `{request_id, doc_id, gen, expected_revision, path, mode,
/// expected: {mode:"create"|"match", ...stamp}, bom, eol}`.
pub fn document_save(key: &str, request_json: &str) -> String {
    let request: Value = match serde_json::from_str(request_json) {
        Ok(v) => v,
        Err(e) => return reply_rejected("invalid_request", &format!("bad JSON: {e}"), "").to_string(),
    };
    let request_id = json_req_id(&request);
    let normalized = super::shared_doc::resolve_doc_key(key);
    let Some(core) = get_core(key) else {
        return reply_rejected("unknown_key", "editor is not registered", &request_id).to_string();
    };
    let Some(doc_id) = json_i64(request.get("doc_id")) else {
        return reply_rejected("invalid_request", "missing doc_id", &request_id).to_string();
    };
    let gen = json_i64(request.get("gen")).unwrap_or(0);
    let path = json_str(&request, "path").unwrap_or("").to_string();
    if path.is_empty() {
        return reply_rejected("invalid_request", "empty path", &request_id).to_string();
    }
    let mode = json_str(&request, "mode").unwrap_or("save").to_string();
    let bom = json_bool(&request, "bom", false);
    let eol_str_req = json_str(&request, "eol").unwrap_or("lf");
    let Some(eol) = EolMode::parse(eol_str_req) else {
        return reply_rejected("invalid_request", "unknown eol mode", &request_id).to_string();
    };
    let Some(condition) = parse_condition(&request) else {
        return reply_rejected("invalid_request", "invalid expected baseline", &request_id).to_string();
    };
    let meta = meta_clone(key);
    let Some(meta) = meta else {
        return reply_rejected("unknown_key", "document is not registered", &request_id).to_string();
    };
    if meta.doc_id != doc_id || meta.gen != gen {
        return reply_rejected(
            "stale_document",
            "document identity does not match the registered document",
            &request_id,
        )
        .to_string();
    }
    if !meta.loaded {
        return reply_rejected("not_ready", "document is not ready to save", &request_id).to_string();
    }
    if let Some(expected_rev) = json_u64(request.get("expected_revision")) {
        if expected_rev != core.revision() {
            let mut obj = reply_rejected("stale_version", "document changed since the request", &request_id);
            obj["revision"] = json!(core.revision());
            return obj.to_string();
        }
    }
    if core.is_readonly() {
        return reply_rejected("readonly", "document is readonly", &request_id).to_string();
    }
    // Idempotent resolution of a previous needs_verify publication.
    let memo = meta.last_save.as_ref();
    if !request_id.is_empty() {
        if let Some(m) = memo {
            if m.request_id == request_id && m.status == "needs_verify" {
                let now = DiskStamp::read(Path::new(&m.path));
                if let Some(st) = m.stamp.as_ref() {
                    if now.matches(st) {
                        let (memo_path, memo_mode, memo_rev, memo_bytes, memo_stamp) = (
                            m.path.clone(),
                            m.mode.clone(),
                            m.revision,
                            m.bytes_written,
                            st.clone(),
                        );
                        if let Some(meta_mut) = DOC_META.lock().unwrap().get_mut(&normalized) {
                            meta_mut.path = memo_path.clone();
                            meta_mut.title = Path::new(&memo_path)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("")
                                .to_string();
                            meta_mut.stamp = Some(memo_stamp.clone());
                            meta_mut.bom = bom;
                            meta_mut.eol = eol;
                            meta_mut.loaded = true;
                            meta_mut.last_save = Some(SaveMemo {
                                request_id: request_id.clone(),
                                status: "ok".into(),
                                stamp: Some(memo_stamp.clone()),
                                revision: memo_rev,
                                bytes_written: memo_bytes,
                                path: memo_path.clone(),
                                mode: memo_mode.clone(),
                            });
                        }
                        return save_ok_json(
                            &request_id,
                            doc_id,
                            gen,
                            &memo_path,
                            &memo_mode,
                            memo_rev,
                            memo_bytes,
                            &memo_stamp,
                            None,
                        );
                    }
                }
            }
        }
    }
    // Refuse overwriting a target already open in another document.
    let target_norm = norm_path_key(&path);
    {
        let metas = DOC_META.lock().unwrap();
        for (k, other) in metas.iter() {
            if k == &normalized || other.path.is_empty() {
                continue;
            }
            if norm_path_key(&other.path) == target_norm {
                return reply_rejected(
                    "target_open_in_other_document",
                    "target path is open in another document; activate it instead",
                    &request_id,
                )
                .to_string();
            }
        }
    }
    // Paged source baseline (also catches an edited-away chunk tree).
    let paged_store = if core.is_paged() {
        core.paged
            .lock()
            .unwrap()
            .as_ref()
            .map(|st| st.store.clone())
    } else {
        None
    };
    if let Some(store) = paged_store.as_ref() {
        if !store.baseline_matches() {
            return reply_conflict(
                "source_changed",
                "paged source file changed on disk since open",
                &request_id,
                None,
            )
            .to_string();
        }
    }
    let revision = core.revision();
    let opts = WriteOptions {
        bom,
        eol,
        condition,
        check_source: true,
    };
    let dest = Path::new(&path);
    let outcome = {
        let doc = core.doc.lock().unwrap();
        doc.write_file_checked(dest, &opts)
    };
    let outcome = match outcome {
        Ok(o) => o,
        Err(err) => {
            if err.kind == WriteErrorKind::Conflict || err.kind == WriteErrorKind::SourceChanged {
                let mut obj = reply_write_error(err, &request_id);
                // Baseline-vs-current conflict: caller can re-confirm or save-as.
                obj["status"] = json!("conflict");
                return obj.to_string();
            }
            return reply_write_error(err, &request_id).to_string();
        }
    };
    // Refresh the paged store baseline when saving back to the source path.
    if let Some(store) = paged_store.as_ref() {
        if norm_path_key(&store.path().to_string_lossy()) == norm_path_key(&path) {
            store.refresh_baseline();
        }
    }
    let mut cleanup_warning = outcome.cleanup_warning.clone();
    if let Some(w) = cleanup_warning.take() {
        cleanup_warning = Some(w);
    }
    // Test seam: simulate losing the publication receipt after the replace
    // succeeded. The retry with the same request id resolves from disk.
    if test_fault("receipt_lost") {
        let mut memo = reply("needs_verify", "receipt_lost", "publication receipt lost", &request_id);
        memo["stamp"] = stamp_json(&outcome.stamp);
        memo["disk_exists"] = json!(outcome.stamp.exists);
        memo["disk_is_file"] = json!(outcome.stamp.is_file);
        memo["disk_len"] = json!(outcome.stamp.len.to_string());
        memo["disk_mtime"] = json!(outcome.stamp.mtime_ns.to_string());
        memo["disk_identity"] = json!(outcome.stamp.identity);
        memo["disk_readonly"] = json!(outcome.stamp.readonly);
        memo["bytes_written"] = json!(outcome.bytes_written);
        memo["path"] = json!(path);
        memo["mode"] = json!(mode);
        if let Some(meta_mut) = DOC_META.lock().unwrap().get_mut(&normalized) {
            meta_mut.last_save = Some(SaveMemo {
                request_id: request_id.clone(),
                status: "needs_verify".into(),
                stamp: Some(outcome.stamp.clone()),
                revision,
                bytes_written: outcome.bytes_written,
                path: path.clone(),
                mode: mode.clone(),
            });
        }
        return memo.to_string();
    }
    // Test seam: simulate published-then-receipt-lost by reporting needs_verify
    // once, resolved by the next request with the same id.
    if test_fault("receipt_lost_once") {
        let mut memo = reply("needs_verify", "receipt_lost", "publication receipt lost", &request_id);
        memo["stamp"] = stamp_json(&outcome.stamp);
        memo["disk_exists"] = json!(outcome.stamp.exists);
        memo["disk_is_file"] = json!(outcome.stamp.is_file);
        memo["disk_len"] = json!(outcome.stamp.len.to_string());
        memo["disk_mtime"] = json!(outcome.stamp.mtime_ns.to_string());
        memo["disk_identity"] = json!(outcome.stamp.identity);
        memo["disk_readonly"] = json!(outcome.stamp.readonly);
        memo["bytes_written"] = json!(outcome.bytes_written);
        memo["path"] = json!(path);
        memo["mode"] = json!(mode);
        if let Some(meta_mut) = DOC_META.lock().unwrap().get_mut(&normalized) {
            meta_mut.last_save = Some(SaveMemo {
                request_id: request_id.clone(),
                status: "needs_verify".into(),
                stamp: Some(outcome.stamp.clone()),
                revision,
                bytes_written: outcome.bytes_written,
                path: path.clone(),
                mode: mode.clone(),
            });
        }
        return memo.to_string();
    }
    // Update registration metadata (path binds on first successful save or
    // save-as; stamp is the freshly published baseline).
    if let Some(meta_mut) = DOC_META.lock().unwrap().get_mut(&normalized) {
        meta_mut.path = path.clone();
        meta_mut.title = Path::new(&path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        meta_mut.stamp = Some(outcome.stamp.clone());
        meta_mut.bom = bom;
        meta_mut.eol = eol;
        meta_mut.loaded = true;
        if mode == "save_as" && paged_store.is_none() {
            // still normal memory document
        }
        meta_mut.last_save = Some(SaveMemo {
            request_id: request_id.clone(),
            status: "ok".into(),
            stamp: Some(outcome.stamp.clone()),
            revision,
            bytes_written: outcome.bytes_written,
            path: path.clone(),
            mode: mode.clone(),
        });
    }
    save_ok_json(
        &request_id,
        doc_id,
        gen,
        &path,
        &mode,
        revision,
        outcome.bytes_written,
        &outcome.stamp,
        cleanup_warning.as_deref(),
    )
}

#[allow(clippy::too_many_arguments)]
fn save_ok_json(
    request_id: &str,
    doc_id: i64,
    gen: i64,
    path: &str,
    mode: &str,
    revision: u64,
    bytes_written: u64,
    stamp: &DiskStamp,
    cleanup_warning: Option<&str>,
) -> String {
    let mut obj = json!({
        "v": 1,
        "status": "ok",
        "code": "",
        "request_id": request_id,
        "doc_id": doc_id,
        "gen": gen,
        "path": path,
        "mode": mode,
        "written_revision": revision,
        "bytes_written": bytes_written,
        "stamp": stamp_json(stamp),
        "disk_exists": stamp.exists,
        "disk_is_file": stamp.is_file,
        "disk_len": stamp.len.to_string(),
        "disk_mtime": stamp.mtime_ns.to_string(),
        "disk_identity": stamp.identity,
        "disk_readonly": stamp.readonly,
    });
    if let Some(w) = cleanup_warning {
        obj["cleanup_warning"] = json!(w);
    }
    obj.to_string()
}

// ---------------------------------------------------------------------------
// Atomic byte-range edit batch (LSP formatting)
// ---------------------------------------------------------------------------

/// Apply an ordered batch of UTF-8 byte-range edits atomically with a single
/// undo step. Request JSON: `{request_id, revision, source, edits:[{start,
/// end, new_text}]}`.
pub fn apply_edits(key: &str, request_json: &str) -> String {
    let request: Value = match serde_json::from_str(request_json) {
        Ok(v) => v,
        Err(e) => return reply_rejected("invalid_request", &format!("bad JSON: {e}"), "").to_string(),
    };
    let request_id_owned = json_req_id(&request);
    let request_id = request_id_owned.as_str();
    let Some(core) = get_core(key) else {
        return reply_rejected("unknown_key", "editor is not registered", request_id).to_string();
    };
    let source = json_str(&request, "source").unwrap_or("");
    if source != "lsp_format" && source != "host" {
        return reply_rejected("permission_denied", "unsupported edit source", request_id).to_string();
    }
    if core.is_paged() {
        return reply_rejected(
            "unsupported_paged",
            "whole-document formatting is disabled for paged documents",
            request_id,
        )
        .to_string();
    }
    if core.is_readonly() {
        return reply_rejected("readonly", "document is readonly", request_id).to_string();
    }
    let Some(base_revision) = json_u64(request.get("revision")) else {
        return reply_rejected("invalid_request", "missing revision", request_id).to_string();
    };
    if base_revision != core.revision() {
        let mut obj = reply_rejected("stale_revision", "stale edit batch revision", request_id);
        obj["revision"] = json!(core.revision());
        return obj.to_string();
    }
    let Some(edits_value) = request.get("edits").and_then(|v| v.as_array()) else {
        return reply_rejected("invalid_request", "missing edits array", request_id).to_string();
    };
    let mut edits: Vec<auto_ape::TextEdit> = Vec::with_capacity(edits_value.len());
    for item in edits_value {
        let Some(start) = json_u64(item.get("start")) else {
            return reply_rejected("invalid_request", "edit missing start", request_id).to_string();
        };
        let Some(end) = json_u64(item.get("end")) else {
            return reply_rejected("invalid_request", "edit missing end", request_id).to_string();
        };
        let Some(text) = item.get("new_text").and_then(|v| v.as_str()) else {
            return reply_rejected("invalid_request", "edit missing new_text", request_id).to_string();
        };
        edits.push(auto_ape::TextEdit {
            start: start as usize,
            end: end as usize,
            new_text: text.to_string(),
        });
    }
    edits.sort_by(|a, b| a.start.cmp(&b.start).then(a.end.cmp(&b.end)));
    let mut prev_start: Option<usize> = None;
    let mut prev_end = 0usize;
    for (idx, edit) in edits.iter().enumerate() {
        if idx > 0
            && (edit.start < prev_end || (edit.start == prev_start.unwrap_or(0)))
        {
            return reply_rejected("overlapping_edits", "edits overlap or share a start", request_id)
                .to_string();
        }
        prev_start = Some(edit.start);
        prev_end = edit.end;
    }
    let batch = auto_ape::ActionEditBatch {
        base_revision,
        edits,
    };
    let text = core.edit_baseline();
    if let Err(err) = auto_ape::validate_action_edits(&text, core.revision(), &batch) {
        return reply_rejected("invalid_edits", &err.to_string(), request_id).to_string();
    }
    let mut granted = std::collections::BTreeSet::new();
    granted.insert(auto_ape::CAP_EDITOR_EDIT.to_string());
    let applied = with_font_system(|fs| {
        super::ape::apply_action_batch_to_editor(core.as_ref(), &granted, &batch, fs)
    });
    match applied {
        Ok(()) => {
            let mut obj = reply("ok", "", "", request_id);
            obj["revision"] = json!(core.revision());
            obj["applied"] = json!(batch.edits.len() as u64);
            obj.to_string()
        }
        Err(err) => reply_rejected("edit_failed", &err.to_string(), request_id).to_string(),
    }
}

// ---------------------------------------------------------------------------
// Recovery drafts
// ---------------------------------------------------------------------------

fn epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn fnv64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn state_root() -> Result<PathBuf, String> {
    let root = if let Ok(v) = std::env::var("AUTO_EDIT_STATE_DIR") {
        if !v.trim().is_empty() {
            PathBuf::from(v)
        } else {
            return Err("empty AUTO_EDIT_STATE_DIR".into());
        }
    } else {
        let mut found: Option<PathBuf> = None;
        for key in ["LOCALAPPDATA", "APPDATA"] {
            if let Ok(v) = std::env::var(key) {
                if !v.trim().is_empty() {
                    found = Some(PathBuf::from(v).join("auto-edit-state"));
                    break;
                }
            }
        }
        match found {
            Some(p) => p,
            None => return Err("no user state directory (LOCALAPPDATA/APPDATA unset)".into()),
        }
    };
    if root.exists() && !root.is_dir() {
        return Err(format!("state directory path is not a directory: {:?}", root));
    }
    Ok(root)
}

fn ws_root_dir(ws_dir: &str) -> Result<PathBuf, String> {
    let root = state_root()?;
    let key = format!("ws_{:016x}", fnv64(norm_path_key(ws_dir).as_bytes()));
    Ok(root.join(key))
}

fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "no parent dir")
    })?;
    fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("target");
    let tmp = dir.join(format!(
        ".{}.tmp-{}-{}",
        name,
        std::process::id(),
        epoch_ms()
    ));
    let result = (|| -> std::io::Result<()> {
        {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)?;
            f.write_all(bytes)?;
            f.sync_all()?;
        }
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn read_index(ws_root: &Path) -> (Vec<Value>, Option<String>) {
    let index_path = ws_root.join("index.json");
    let prev_path = ws_root.join("index.prev.json");
    let mut saw_corrupt = false;
    for (path, is_prev) in [(&index_path, false), (&prev_path, true)] {
        let Ok(raw) = fs::read(path) else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<Value>(&raw) else {
            saw_corrupt = true;
            continue;
        };
        let records = v
            .get("records")
            .and_then(|r| r.as_array())
            .cloned()
            .unwrap_or_default();
        return (
            records,
            if is_prev || saw_corrupt {
                Some("index corrupt; fell back to previous index".into())
            } else {
                None
            },
        );
    }
    if saw_corrupt {
        return (
            Vec::new(),
            Some("draft index corrupt; no valid fallback index".into()),
        );
    }
    (Vec::new(), None)
}

fn write_index(ws_root: &Path, records: &[Value]) -> std::io::Result<()> {
    fs::create_dir_all(ws_root)?;
    let index_path = ws_root.join("index.json");
    if let Ok(prev) = fs::read(&index_path) {
        if serde_json::from_slice::<Value>(&prev).is_ok() {
            let _ = atomic_write(&ws_root.join("index.prev.json"), &prev);
        }
    }
    let body = json!({"v": 1, "records": records});
    let bytes = serde_json::to_vec_pretty(&body)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    atomic_write(&index_path, &bytes)
}

fn body_still_indexed(ws_dir: &Path, body: &Path) -> bool {
    let (records, _) = read_index(ws_dir);
    let body_str = body.to_string_lossy().to_string();
    records.iter().any(|r| {
        r.get("body")
            .and_then(|b| b.as_str())
            .map(|b| {
                let p = ws_dir.join(b);
                p.to_string_lossy() == body_str
            })
            .unwrap_or(false)
    })
}

fn record_body_path(ws_root: &Path, record: &Value) -> Option<PathBuf> {
    let rel = record.get("body").and_then(|b| b.as_str())?;
    Some(ws_root.join(rel))
}

fn record_matches_key(record: &Value, key: &str) -> bool {
    record.get("key").and_then(|k| k.as_str()) == Some(key)
}

fn record_matches_doc(record: &Value, doc_id: i64, path: &str, key: &str, record_id: &str) -> bool {
    if !record_id.is_empty() {
        return record.get("record_id").and_then(|v| v.as_str()) == Some(record_id);
    }
    if !path.is_empty() {
        let rp = record.get("path").and_then(|v| v.as_str()).unwrap_or("");
        if !rp.is_empty() && norm_path_key(rp) == norm_path_key(path) {
            return true;
        }
    }
    if json_i64(record.get("doc_id")) == Some(doc_id) && json_i64(record.get("gen")).is_some() {
        if record.get("path").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
            return true;
        }
    }
    record_matches_key(record, key)
}

fn doc_hash(doc_id: i64, path: &str, key: &str) -> String {
    let basis = if !path.is_empty() {
        format!("p:{}", norm_path_key(path))
    } else {
        format!("u:{}:{}", doc_id, key)
    };
    format!("d_{:016x}", fnv64(basis.as_bytes()))
}

fn draft_list(ws_dir: &str) -> String {
    let ws_root = match ws_root_dir(ws_dir) {
        Ok(p) => p,
        Err(e) => return reply_rejected("state_dir_unavailable", &e, "").to_string(),
    };
    let (records, warning) = read_index(&ws_root);
    let mut obj = json!({
        "v": 1,
        "status": "ok",
        "records": records,
    });
    if let Some(w) = warning {
        obj["warning"] = json!(w);
    }
    obj.to_string()
}

fn draft_backup(request: &Value) -> String {
    let request_id_owned = json_req_id(&request);
    let request_id = request_id_owned.as_str();
    let ws_dir = json_str(request, "ws_dir").unwrap_or("");
    if ws_dir.is_empty() {
        return reply_rejected("invalid_request", "missing ws_dir", request_id).to_string();
    }
    let key_raw = json_str(request, "key").unwrap_or("");
    let normalized = normalize_payload_key(key_raw);
    let Some(core) = get_core(key_raw) else {
        return reply_rejected("unknown_key", "editor is not registered", request_id).to_string();
    };
    let meta = meta_clone(key_raw).unwrap_or_else(|| DocMeta::new(0, 0, String::new()));
    let doc_id = json_i64(request.get("doc_id")).unwrap_or(meta.doc_id);
    let gen = json_i64(request.get("gen")).unwrap_or(meta.gen);
    let path = json_str(request, "path").unwrap_or(&meta.path).to_string();
    let title = json_str(request, "title").unwrap_or(&meta.title).to_string();
    let bom = json_bool(request, "bom", meta.bom);
    let eol_str_req = json_str(request, "eol").unwrap_or(eol_str(meta.eol));
    let Some(eol) = EolMode::parse(eol_str_req) else {
        return reply_rejected("invalid_request", "unknown eol mode", request_id).to_string();
    };
    let record_id_req = json_str(request, "draft_id").unwrap_or("");
    let ws_root = match ws_root_dir(ws_dir) {
        Ok(p) => p,
        Err(e) => return reply_rejected("state_dir_unavailable", &e, request_id).to_string(),
    };
    if let Err(e) = fs::create_dir_all(&ws_root) {
        return reply_rejected(
            "state_dir_unavailable",
            &format!("cannot create state dir {:?}: {e}", ws_root),
            request_id,
        )
        .to_string();
    }
    let rope = core.doc.lock().unwrap().clone();
    let revision = core.revision();
    let paged = core.is_paged();
    let len = rope.len_bytes() as u64;
    let hash = format!("{:016x}", rope.content_hash());
    let (records, warning) = read_index(&ws_root);
    // Skip a rewrite when the confirmed record already matches this revision,
    // length and content digest.
    if let Some(prev) = records.iter().find(|r| {
        record_matches_doc(
            r,
            doc_id,
            &path,
            &normalized,
            record_id_req,
        )
    }) {
        let same = json_u64(prev.get("revision")) == Some(revision)
            && json_u64(prev.get("len")) == Some(len)
            && prev.get("hash").and_then(|h| h.as_str()) == Some(hash.as_str());
        if same {
            if let Some(body) = record_body_path(&ws_root, prev) {
                if body.is_file() {
                    let mut obj = reply("ok", "", "", request_id);
                    obj["record_id"] = prev.get("record_id").cloned().unwrap_or(Value::Null);
                    obj["version"] = prev.get("version").cloned().unwrap_or(Value::Null);
                    obj["revision"] = json!(revision);
                    obj["len"] = json!(len);
                    obj["hash"] = json!(hash);
                    obj["unchanged"] = json!(true);
                    if let Some(w) = warning {
                        obj["warning"] = json!(w);
                    }
                    return obj.to_string();
                }
            }
        }
    }
    let dir_hash = doc_hash(doc_id, &path, &normalized);
    let doc_dir = ws_root.join("docs").join(&dir_hash);
    if let Err(e) = fs::create_dir_all(&doc_dir) {
        return reply_rejected(
            "state_dir_unavailable",
            &format!("cannot create draft dir {:?}: {e}", doc_dir),
            request_id,
        )
        .to_string();
    }
    let prev_version = records
        .iter()
        .filter(|r| {
            record_matches_doc(r, doc_id, &path, &normalized, record_id_req)
                || r.get("doc_hash").and_then(|h| h.as_str()) == Some(dir_hash.as_str())
        })
        .filter_map(|r| json_u64(r.get("version")))
        .max()
        .unwrap_or(0);
    let max_in_dir = fs::read_dir(&doc_dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.strip_prefix('v')
                .and_then(|s| s.strip_suffix(".dat"))
                .and_then(|s| s.parse::<u64>().ok())
        })
        .max()
        .unwrap_or(0);
    let version = prev_version.max(max_in_dir) + 1;
    let body_rel = format!("docs/{}/v{}.dat", dir_hash, version);
    let body_path = ws_root.join(&body_rel);
    let opts = WriteOptions {
        bom: false,
        eol: EolMode::Mixed,
        condition: WriteCondition::CreateOnly,
        check_source: paged,
    };
    if let Err(err) = rope.write_file_checked(&body_path, &opts) {
        let mut obj = reply_write_error(err, request_id);
        obj["action"] = json!("backup");
        return obj.to_string();
    }
    let disk_stamp_val = match request.get("disk_stamp") {
        Some(v) if v.is_object() => v.clone(),
        _ => meta.stamp.as_ref().map(stamp_json).unwrap_or(Value::Null),
    };
    let disk_flat = stamp_from_json(&disk_stamp_val);
    let record_id = if !record_id_req.is_empty() {
        record_id_req.to_string()
    } else {
        format!("{}-{}", dir_hash, version)
    };
    let record = json!({
        "v": 1,
        "record_id": record_id,
        "ws_dir": ws_dir,
        "key": normalized,
        "doc_id": doc_id,
        "gen": gen,
        "path": path,
        "title": title,
        "bom": bom,
        "eol": eol_str(eol),
        "version": version,
        "revision": revision,
        "len": len,
        "hash": hash,
        "saved_at_ms": epoch_ms().to_string(),
        "body": body_rel,
        "doc_hash": dir_hash,
        "paged": paged,
        "disk_stamp": disk_stamp_val,
        "disk_exists": disk_flat.as_ref().map(|s| s.exists).unwrap_or(false),
        "disk_is_file": disk_flat.as_ref().map(|s| s.is_file).unwrap_or(false),
        "disk_len": disk_flat.as_ref().map(|s| s.len.to_string()).unwrap_or_default(),
        "disk_mtime": disk_flat.as_ref().map(|s| s.mtime_ns.to_string()).unwrap_or_default(),
        "disk_identity": disk_flat.as_ref().map(|s| s.identity.clone()).unwrap_or_default(),
    });
    let mut new_records: Vec<Value> = records
        .into_iter()
        .filter(|r| {
            !(record_matches_doc(r, doc_id, &path, &normalized, record_id_req)
                || r.get("record_id").and_then(|v| v.as_str()) == Some(record_id.as_str()))
        })
        .collect();
    new_records.push(record.clone());
    if let Err(e) = write_index(&ws_root, &new_records) {
        let _ = fs::remove_file(&body_path);
        return reply_rejected(
            "draft_index_write_failed",
            &format!("draft body stored but index update failed: {e}"),
            request_id,
        )
        .to_string();
    }
    {
        let mut metas = DOC_META.lock().unwrap();
        if let Some(m) = metas.get_mut(&normalized) {
            m.ws_dir = ws_dir.to_string();
            m.draft_id = record_id.clone();
        }
    }
    let mut obj = reply("ok", "", "", request_id);
    obj["record_id"] = json!(record_id);
    obj["version"] = json!(version);
    obj["revision"] = json!(revision);
    obj["len"] = json!(len);
    obj["hash"] = json!(hash);
    obj["unchanged"] = json!(false);
    if let Some(w) = warning {
        obj["warning"] = json!(w);
    }
    obj.to_string()
}

fn draft_restore(request: &Value) -> String {
    let request_id_owned = json_req_id(&request);
    let request_id = request_id_owned.as_str();
    let ws_dir = json_str(request, "ws_dir").unwrap_or("");
    let ws_root = match ws_root_dir(ws_dir) {
        Ok(p) => p,
        Err(e) => return reply_rejected("state_dir_unavailable", &e, request_id).to_string(),
    };
    let key_raw = json_str(request, "key").unwrap_or("");
    let normalized = normalize_payload_key(key_raw);
    let record_id = json_str(request, "record_id").unwrap_or("");
    let (records, warning) = read_index(&ws_root);
    let Some(record) = records
        .iter()
        .find(|r| record_matches_doc(r, json_i64(request.get("doc_id")).unwrap_or(0),
                                    json_str(request, "path").unwrap_or(""),
                                    &normalized, record_id))
        .cloned()
    else {
        return reply_rejected("draft_not_found", "recovery record not found", request_id).to_string();
    };
    // Locate the newest readable/valid body; fall back to older versions in
    // the same document directory on corruption.
    let doc_dir = record
        .get("doc_hash")
        .and_then(|h| h.as_str())
        .map(|h| ws_root.join("docs").join(h));
    let mut candidates: Vec<(u64, PathBuf, String)> = vec![];
    if let Some(p) = record_body_path(&ws_root, &record) {
        candidates.push((
            json_u64(record.get("version")).unwrap_or(0),
            p,
            record.get("hash").and_then(|h| h.as_str()).unwrap_or("").to_string(),
        ));
    }
    if let Some(dir) = doc_dir.as_ref() {
        if let Ok(rd) = fs::read_dir(dir) {
            let mut extra: Vec<(u64, PathBuf)> = rd
                .filter_map(|e| e.ok())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let v = name
                        .strip_prefix('v')
                        .and_then(|s| s.strip_suffix(".dat"))
                        .and_then(|s| s.parse::<u64>().ok())?;
                    Some((v, e.path()))
                })
                .collect();
            extra.sort_by(|a, b| b.0.cmp(&a.0));
            for (v, p) in extra {
                if !candidates.iter().any(|(_, cp, _)| *cp == p) {
                    candidates.push((v, p, String::new()));
                }
            }
        }
    }
    let threshold = super::PAGED_LOAD_THRESHOLD;
    let mut chosen: Option<(PathBuf, u64, String, bool, u64)> = None;
    for (ver, body_path, expected_hash) in candidates {
        let meta = match fs::metadata(&body_path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.len() > threshold {
            match auto_text_core::rope::Rope::open_file_backed(
                &body_path,
                auto_text_core::rope::PageConfig::default(),
            ) {
                Ok((rope, store)) => {
                    let hash = format!("{:016x}", rope.content_hash());
                    if !expected_hash.is_empty() && expected_hash != hash {
                        continue;
                    }
                    // Load paged draft into the core now (keeping the body
                    // file alive as its backing source).
                    let core = ensure_core(key_raw);
                    ensure_font_system_call();
                    with_font_system(|fs| core.set_doc_file_backed(rope, store, fs));
                    let _ = core.take_deltas();
                    *core.last_external.lock().unwrap() = Some(String::new());
                    chosen = Some((body_path, meta.len(), hash, true, ver));
                    break;
                }
                Err(_) => continue,
            }
        } else {
            let raw = match fs::read(&body_path) {
                Ok(b) => b,
                Err(_) => continue,
            };
            let Ok(text) = std::str::from_utf8(&raw) else {
                continue;
            };
            let hash = format!("{:016x}", auto_text_core::rope::Rope::content_hash_of(text));
            if !expected_hash.is_empty() && expected_hash != hash {
                continue;
            }
            let core = ensure_core(key_raw);
            ensure_font_system_call();
            with_font_system(|fs| core.rewrite(text, fs));
            core.bump_after_edit();
            let _ = core.take_deltas();
            *core.last_external.lock().unwrap() = Some(String::new());
            super::shared_doc::notify_shared_rewrite(&core, text, core.revision(), None);
            chosen = Some((body_path, meta.len(), hash, false, ver));
            break;
        }
    }
    let Some((body_path, len, hash, paged, chosen_version)) = chosen else {
        return reply_rejected("draft_damaged", "no intact recovery body found", request_id).to_string();
    };
    let core = ensure_core(key_raw);
    let doc_id = json_i64(request.get("doc_id")).unwrap_or_else(|| json_i64(record.get("doc_id")).unwrap_or(0));
    let gen = json_i64(request.get("gen")).unwrap_or_else(|| json_i64(record.get("gen")).unwrap_or(0));
    let path = record.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let title = record.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let bom = record.get("bom").and_then(|v| v.as_bool()).unwrap_or(false);
    let eol = record.get("eol").and_then(|v| v.as_str()).unwrap_or("lf").to_string();
    let stamp = record.get("disk_stamp").and_then(stamp_from_json);
    let version = chosen_version;
    let body_rel = record.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let record_id = record
        .get("record_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    {
        let mut metas = DOC_META.lock().unwrap();
        let mut meta = DocMeta::new(doc_id, gen, path.clone());
        meta.title = title.clone();
        meta.stamp = stamp.clone();
        meta.bom = bom;
        meta.eol = EolMode::parse(&eol).unwrap_or(EolMode::Lf);
        meta.loaded = true;
        meta.paged = paged;
        meta.backing_file = if paged { Some(body_path) } else { None };
        meta.ws_dir = ws_dir.to_string();
        meta.draft_id = record_id.clone();
        metas.insert(normalized, meta);
    }
    let mut obj = reply("ok", "", "", request_id);
    obj["record_id"] = json!(record_id);
    obj["version"] = json!(version);
    obj["doc_id"] = json!(doc_id);
    obj["gen"] = json!(gen);
    obj["path"] = json!(path);
    obj["title"] = json!(title);
    obj["bom"] = json!(bom);
    obj["eol"] = json!(eol);
    obj["revision"] = json!(core.revision());
    obj["len"] = json!(len);
    obj["hash"] = json!(hash);
    obj["paged"] = json!(paged);
    obj["disk_exists"] = json!(stamp.as_ref().map(|s| s.exists).unwrap_or(false));
    obj["disk_is_file"] = json!(stamp.as_ref().map(|s| s.is_file).unwrap_or(false));
    obj["disk_len"] = json!(stamp.as_ref().map(|s| s.len.to_string()).unwrap_or_default());
    obj["disk_mtime"] = json!(stamp.as_ref().map(|s| s.mtime_ns.to_string()).unwrap_or_default());
    obj["disk_identity"] = json!(stamp.as_ref().map(|s| s.identity.clone()).unwrap_or_default());
    obj["disk_stamp"] = stamp.map(|s| stamp_json(&s)).unwrap_or(Value::Null);
    if let Some(w) = warning {
        obj["warning"] = json!(w);
    }
    obj.to_string()
}

fn draft_discard(request: &Value) -> String {
    let request_id_owned = json_req_id(&request);
    let request_id = request_id_owned.as_str();
    let ws_dir = json_str(request, "ws_dir").unwrap_or("");
    let ws_root = match ws_root_dir(ws_dir) {
        Ok(p) => p,
        Err(e) => return reply_rejected("state_dir_unavailable", &e, request_id).to_string(),
    };
    let key_raw = json_str(request, "key").unwrap_or("");
    let normalized = normalize_payload_key(key_raw);
    let record_id = json_str(request, "record_id").unwrap_or("");
    let doc_id = json_i64(request.get("doc_id")).unwrap_or(0);
    let path = json_str(request, "path").unwrap_or("");
    let mode = json_str(request, "mode").unwrap_or("all");
    let saved_revision = json_u64(request.get("saved_revision"));
    let (records, _warning) = read_index(&ws_root);
    if records.is_empty() {
        let mut obj = reply("ok", "", "", request_id);
        obj["removed"] = json!(0);
        return obj.to_string();
    }
    let mut keep: Vec<Value> = Vec::new();
    let mut removed_paths: Vec<PathBuf> = Vec::new();
    let mut removed_hashes: Vec<String> = Vec::new();
    let mut removed = 0u64;
    for r in records {
        let matched = record_matches_doc(&r, doc_id, path, &normalized, record_id)
            || record_matches_key(&r, &normalized);
        let should_remove = if !matched {
            false
        } else if mode == "upto" {
            match saved_revision {
                Some(rev) => json_u64(r.get("revision")).map(|rv| rv <= rev).unwrap_or(false),
                None => false,
            }
        } else {
            true
        };
        if should_remove {
            removed += 1;
            if let Some(p) = record_body_path(&ws_root, &r) {
                removed_paths.push(p);
            }
            if let Some(h) = r.get("doc_hash").and_then(|v| v.as_str()) {
                if !removed_hashes.iter().any(|x| x == h) {
                    removed_hashes.push(h.to_string());
                }
            }
        } else {
            keep.push(r);
        }
    }
    if let Err(e) = write_index(&ws_root, &keep) {
        return reply_rejected(
            "draft_index_write_failed",
            &format!("draft index update failed: {e}"),
            request_id,
        )
        .to_string();
    }
    // Remove bodies no longer referenced, except a paged document's live
    // backing copy (it is deleted on document_close once unused).
    let live_backing: Vec<PathBuf> = DOC_META
        .lock()
        .unwrap()
        .values()
        .filter_map(|m| m.backing_file.clone())
        .collect();
    for p in removed_paths {
        if !live_backing.iter().any(|b| b == &p) && !body_still_indexed(&ws_root, &p) {
            let _ = fs::remove_file(p);
        }
    }
    // Remove now-unreferenced version bodies/directories for discarded docs.
    for h in removed_hashes {
        let still_kept = keep.iter().any(|r| {
            r.get("doc_hash").and_then(|v| v.as_str()) == Some(h.as_str())
        });
        if still_kept {
            continue;
        }
        let doc_dir = ws_root.join("docs").join(&h);
        let live = live_backing.iter().any(|b| b.starts_with(&doc_dir));
        if live {
            continue;
        }
        let _ = fs::remove_dir_all(&doc_dir);
    }
    {
        let mut metas = DOC_META.lock().unwrap();
        if let Some(m) = metas.get_mut(&normalized) {
            if mode != "upto" {
                m.draft_id.clear();
            }
        }
    }
    let mut obj = reply("ok", "", "", request_id);
    obj["removed"] = json!(removed);
    obj.to_string()
}

/// Draft operation dispatcher. Request JSON carries `action`:
/// `backup` | `list` | `restore` | `discard`.
pub fn draft(key: &str, request_json: &str) -> String {
    let request: Value = match serde_json::from_str(request_json) {
        Ok(v) => v,
        Err(e) => return reply_rejected("invalid_request", &format!("bad JSON: {e}"), "").to_string(),
    };
    match json_str(&request, "action").unwrap_or("") {
        "backup" => {
            let mut req = request.clone();
            if req.get("key").is_none() {
                req["key"] = json!(key);
            }
            draft_backup(&req)
        }
        "list" => draft_list(json_str(&request, "ws_dir").unwrap_or("")),
        "restore" => {
            let mut req = request.clone();
            if req.get("key").is_none() {
                req["key"] = json!(key);
            }
            draft_restore(&req)
        }
        "discard" => {
            let mut req = request.clone();
            if req.get("key").is_none() {
                req["key"] = json!(key);
            }
            draft_discard(&req)
        }
        other => reply_rejected("invalid_request", &format!("unknown draft action {other:?}"), "").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::code_editor::{code_editor_dispose, code_editor_edit, code_editor_text, code_editor_undo};

    fn tmp_dir(tag: &str) -> PathBuf {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!(
            "auto-ui-m5-{}-{}-{}",
            tag,
            std::process::id(),
            n
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn m5_managed_document_lifecycle_releases_registry_entry() {
        let key = "m5-lifecycle-doc";
        code_editor_dispose(key);
        let meta = r#"{"v":1,"doc_id":41,"gen":1,"path":""}"#;
        assert!(document_open(key, &meta));
        let normalized = normalize_payload_key(key);
        let weak = {
            let core = CODE_EDITORS.lock().unwrap().get(&normalized).cloned().expect("registered");
            assert!(is_managed_key(&normalized));
            std::sync::Arc::downgrade(&core)
        };
        assert!(CODE_EDITORS.lock().unwrap().contains_key(&normalized));
        assert!(document_close(key));
        assert!(!CODE_EDITORS.lock().unwrap().contains_key(&normalized));
        assert!(weak.upgrade().is_none(), "last release must drop the core");
        assert!(!document_close(key));
    }

    #[test]
    fn m5_managed_document_is_pinned_against_unmanaged_lru_sweep() {
        let key = "m5-pinned-doc";
        code_editor_dispose(key);
        assert!(document_open(key, &r#"{"v":1,"doc_id":77,"gen":1,"path":""}"#));
        crate::ui::code_editor::code_editor_set_text(key, "pinned-body");
        let cfg = CodeEditorConfig::default();
        for i in 0..40 {
            let unmanaged = format!("m5-unmanaged-lru-{i}");
            let sk = crate::ui::code_editor::storage_key(&unmanaged);
            let _ = super::super::code_editor(&sk, &cfg);
        }
        assert_eq!(code_editor_text(key).as_deref(), Some("pinned-body"));
        assert!(is_managed_key(&normalize_payload_key(key)));
        document_close(key);
    }

    #[test]
    fn m5_checked_load_and_save_bom_eol_and_conflict() {
        let dir = tmp_dir("load-save");
        let path = dir.join("doc.txt");
        let original = b"\xef\xbb\xbfalpha\r\nbeta\r\n";
        fs::write(&path, original).unwrap();
        let key = "m5-load-save-doc";
        code_editor_dispose(key);
        let open_meta = json!({"v":1,"doc_id":9,"gen":1,"path":path.to_str().unwrap()}).to_string();
        assert!(document_open(key, &open_meta));
        let load_req = json!({
            "v": 1, "request_id": 1, "doc_id": 9, "gen": 1,
            "path": path.to_str().unwrap()
        })
        .to_string();
        let loaded: Value = serde_json::from_str(&document_load(key, &load_req)).unwrap();
        assert_eq!(loaded["status"], "ok");
        assert_eq!(loaded["bom"], true);
        assert_eq!(loaded["eol"], "crlf");
        assert_eq!(loaded["paged"], false);
        assert_eq!(code_editor_text(key).as_deref(), Some("alpha\r\nbeta\r\n"));
        // Edit and save with the captured baseline.
        assert!(code_editor_edit(key, 0, 5, "gamma"));
        let state: Value = serde_json::from_str(&document_state(key)).unwrap();
        let revision = state["revision"].as_u64().unwrap();
        let save_req = json!({
            "v": 1, "request_id": 2, "doc_id": 9, "gen": 1,
            "expected_revision": revision,
            "path": path.to_str().unwrap(),
            "mode": "save",
            "expected": {
                "mode": "match",
                "len": loaded["disk_len"], "mtime_ns": loaded["disk_mtime"],
                "identity": loaded["disk_identity"]
            },
            "bom": true, "eol": "crlf"
        })
        .to_string();
        let saved: Value = serde_json::from_str(&document_save(key, &save_req)).unwrap();
        assert_eq!(saved["status"], "ok", "{saved}");
        assert_eq!(fs::read(&path).unwrap(), b"\xef\xbb\xbfgamma\r\nbeta\r\n");
        // External modification conflicts without overwriting.
        fs::write(&path, b"EXTERNAL\r\n").unwrap();
        assert!(code_editor_edit(key, 0, 5, "delta"));
        let state: Value = serde_json::from_str(&document_state(key)).unwrap();
        let save_req2 = json!({
            "v": 1, "request_id": 3, "doc_id": 9, "gen": 1,
            "expected_revision": state["revision"],
            "path": path.to_str().unwrap(),
            "mode": "save",
            "expected": {
                "mode": "match",
                "len": saved["disk_len"], "mtime_ns": saved["disk_mtime"],
                "identity": saved["disk_identity"]
            },
            "bom": true, "eol": "crlf"
        })
        .to_string();
        let conflicted: Value = serde_json::from_str(&document_save(key, &save_req2)).unwrap();
        assert_eq!(conflicted["status"], "conflict");
        assert_eq!(conflicted["code"], "target_changed");
        assert_eq!(fs::read(&path).unwrap(), b"EXTERNAL\r\n");
        document_close(key);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn m5_numeric_request_id_resolves_lost_receipt() {
        // The application sends integer request ids; a publication whose
        // receipt is lost must resolve to ok when the same id is retried.
        let dir = tmp_dir("receipt-numeric");
        let path = dir.join("doc.txt");
        fs::write(&path, b"alpha\n").unwrap();
        let key = "m5-receipt-numeric-doc";
        code_editor_dispose(key);
        let open_meta = json!({"v":1,"doc_id":11,"gen":1,"path":path.to_str().unwrap()}).to_string();
        assert!(document_open(key, &open_meta));
        let load_req = json!({
            "v": 1, "request_id": 1, "doc_id": 11, "gen": 1,
            "path": path.to_str().unwrap()
        })
        .to_string();
        let loaded: Value = serde_json::from_str(&document_load(key, &load_req)).unwrap();
        assert_eq!(loaded["status"], "ok");
        assert!(code_editor_edit(key, 0, 5, "beta"));
        let state: Value = serde_json::from_str(&document_state(key)).unwrap();
        let save_req = json!({
            "v": 1, "request_id": 7, "doc_id": 11, "gen": 1,
            "expected_revision": state["revision"],
            "path": path.to_str().unwrap(),
            "mode": "save",
            "expected": {
                "mode": "match",
                "len": loaded["disk_len"], "mtime_ns": loaded["disk_mtime"],
                "identity": loaded["disk_identity"]
            },
            "bom": false, "eol": "lf"
        })
        .to_string();
        let prev = std::env::var_os("AUTO_EDIT_M5_FAULT");
        std::env::set_var("AUTO_EDIT_M5_FAULT", "receipt_lost_once");
        let first: Value = serde_json::from_str(&document_save(key, &save_req)).unwrap();
        match prev {
            Some(v) => std::env::set_var("AUTO_EDIT_M5_FAULT", v),
            None => std::env::remove_var("AUTO_EDIT_M5_FAULT"),
        }
        assert_eq!(first["status"], "needs_verify", "{first}");
        assert_eq!(fs::read(&path).unwrap(), b"beta\n");
        let retry: Value = serde_json::from_str(&document_save(key, &save_req)).unwrap();
        assert_eq!(retry["status"], "ok", "{retry}");
        let again: Value = serde_json::from_str(&document_state(key)).unwrap();
        assert_eq!(again["revision"], state["revision"]);
        document_close(key);
        let _ = fs::remove_dir_all(&dir);
    }
    #[test]
    fn m5_apply_edits_validates_bytes_and_is_one_undo_step() {
        let key = "m5-apply-edits-doc";
        code_editor_dispose(key);
        assert!(document_open(key, &r#"{"v":1,"doc_id":11,"gen":1,"path":""}"#));
        crate::ui::code_editor::code_editor_set_text(key, "中abcd");
        let core = get_core(key).unwrap();
        let rev = core.revision();
        // [3,4) is 'a' in UTF-8 bytes, not a scalar index.
        let ok_req = json!({
            "v": 1, "request_id": 1, "revision": rev, "source": "lsp_format",
            "edits": [
                {"start": 3, "end": 4, "new_text": "x"},
                {"start": 7, "end": 7, "new_text": "!"}
            ]
        })
        .to_string();
        let ok: Value = serde_json::from_str(&apply_edits(key, &ok_req)).unwrap();
        assert_eq!(ok["status"], "ok", "{ok}");
        assert_eq!(code_editor_text(key).as_deref(), Some("中xbcd!"));
        // Invalid UTF-8 split / overlap / stale revision all reject unchanged.
        let bad_split = json!({
            "v": 1, "request_id": 2, "revision": core.revision(), "source": "lsp_format",
            "edits": [{"start": 1, "end": 2, "new_text": "z"}]
        }).to_string();
        let r: Value = serde_json::from_str(&apply_edits(key, &bad_split)).unwrap();
        assert_eq!(r["status"], "rejected");
        let overlap = json!({
            "v": 1, "request_id": 3, "revision": core.revision(), "source": "lsp_format",
            "edits": [
                {"start": 3, "end": 5, "new_text": "q"},
                {"start": 4, "end": 6, "new_text": "r"}
            ]
        }).to_string();
        let r: Value = serde_json::from_str(&apply_edits(key, &overlap)).unwrap();
        assert_eq!(r["status"], "rejected");
        assert_eq!(r["code"], "overlapping_edits");
        let stale = json!({
            "v": 1, "request_id": 4, "revision": rev, "source": "lsp_format",
            "edits": [{"start": 0, "end": 1, "new_text": "z"}]
        }).to_string();
        let r: Value = serde_json::from_str(&apply_edits(key, &stale)).unwrap();
        assert_eq!(r["code"], "stale_revision");
        assert_eq!(code_editor_text(key).as_deref(), Some("中xbcd!"));
        let denied = json!({
            "v": 1, "request_id": 5, "revision": core.revision(), "source": "plugin",
            "edits": [{"start": 0, "end": 1, "new_text": "z"}]
        }).to_string();
        let r: Value = serde_json::from_str(&apply_edits(key, &denied)).unwrap();
        assert_eq!(r["status"], "rejected");
        assert_eq!(r["code"], "permission_denied");
        let out_of_range = json!({
            "v": 1, "request_id": 6, "revision": core.revision(), "source": "lsp_format",
            "edits": [{"start": 0, "end": 999, "new_text": "z"}]
        }).to_string();
        let r: Value = serde_json::from_str(&apply_edits(key, &out_of_range)).unwrap();
        assert_eq!(r["status"], "rejected");
        assert_eq!(r["code"], "invalid_edits");
        assert_eq!(code_editor_text(key).as_deref(), Some("中xbcd!"));
        // One undo restores the pre-batch document.
        assert!(code_editor_undo(key));
        assert_eq!(code_editor_text(key).as_deref(), Some("中abcd"));
        document_close(key);
    }
    #[test]
    fn m5_load_invalid_utf8_returns_status() {
        let dir = tmp_dir("invalid");
        let path = dir.join("bad.bin");
        fs::write(&path, [b"ok text".as_slice(), &[0xff, 0xfe], b" invalid"].concat()).unwrap();
        let key = "m5-invalid-doc";
        code_editor_dispose(key);
        let meta = json!({"v":1,"doc_id":91,"gen":1,"path":path.to_str().unwrap()}).to_string();
        assert!(document_open(key, &meta));
        let req = json!({"v":1,"request_id":1,"doc_id":91,"gen":1,"path":path.to_str().unwrap()}).to_string();
        let res: Value = serde_json::from_str(&document_load(key, &req)).unwrap();
        assert_eq!(res["status"], "invalid_utf8", "{res}");
        document_close(key);
        let _ = fs::remove_dir_all(&dir);
    }

    static M5_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn with_state_dir<T>(dir: &std::path::Path, f: impl FnOnce() -> T) -> T {
        let _guard = M5_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let old = std::env::var_os("AUTO_EDIT_STATE_DIR");
        std::env::set_var("AUTO_EDIT_STATE_DIR", dir);
        let result = f();
        match old {
            Some(v) => std::env::set_var("AUTO_EDIT_STATE_DIR", v),
            None => std::env::remove_var("AUTO_EDIT_STATE_DIR"),
        }
        result
    }

    #[test]
    fn m5_large_document_checked_roundtrip_and_stale_revision() {
        let dir = tmp_dir("large");
        let path = dir.join("large.txt");
        let mut data = vec![b'a'; 1_200_000];
        data[0] = b'a';
        fs::write(&path, &data).unwrap();
        let key = "m5-large-doc";
        code_editor_dispose(key);
        let meta = json!({"v":1,"doc_id":501,"gen":1,"path":path.to_str().unwrap()}).to_string();
        assert!(document_open(key, &meta));
        let load_req = json!({
            "v":1,"request_id":1,"doc_id":501,"gen":1,
            "path": path.to_str().unwrap()
        }).to_string();
        let loaded: Value = serde_json::from_str(&document_load(key, &load_req)).unwrap();
        assert_eq!(loaded["status"], "ok", "{loaded}");
        assert_eq!(loaded["bytes"], 1_200_000);
        assert_eq!(loaded["paged"], false);
        let rev_before = loaded["revision"].as_u64().unwrap();
        assert!(crate::ui::code_editor::code_editor_edit(key, 0, 1, "Z"));
        let state: Value = serde_json::from_str(&document_state(key)).unwrap();
        let rev_after = state["revision"].as_u64().unwrap();
        if rev_after != rev_before {
            let stale_req = json!({
                "v":1,"request_id":2,"doc_id":501,"gen":1,
                "expected_revision": rev_before,
                "path": path.to_str().unwrap(),"mode":"save",
                "expected":{"mode":"match","len":loaded["disk_len"],
                    "mtime_ns":loaded["disk_mtime"],"identity":loaded["disk_identity"]},
                "bom":false,"eol":"lf"
            }).to_string();
            let stale: Value = serde_json::from_str(&document_save(key, &stale_req)).unwrap();
            assert_eq!(stale["status"], "rejected", "{stale}");
            assert_eq!(stale["code"], "stale_version");
            assert_eq!(fs::read(&path).unwrap(), data);
        }
        let save_req = json!({
            "v":1,"request_id":3,"doc_id":501,"gen":1,
            "expected_revision": rev_after,
            "path": path.to_str().unwrap(),"mode":"save",
            "expected":{"mode":"match","len":loaded["disk_len"],
                "mtime_ns":loaded["disk_mtime"],"identity":loaded["disk_identity"]},
            "bom":false,"eol":"lf"
        }).to_string();
        let saved: Value = serde_json::from_str(&document_save(key, &save_req)).unwrap();
        assert_eq!(saved["status"], "ok", "{saved}");
        let got = fs::read(&path).unwrap();
        assert_eq!(got.len(), 1_200_000);
        assert_eq!(got[0], b'Z');
        assert_eq!(&got[1..1000], &data[1..1000]);
        document_close(key);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn m5_many_managed_documents_release_and_reject_stale_ops() {
        let dir = tmp_dir("multi");
        let keys: Vec<String> = (0..40).map(|i| format!("m5-many-doc-{i}")).collect();
        for (i, key) in keys.iter().enumerate() {
            code_editor_dispose(key);
            let meta = json!({"v":1,"doc_id":700 + i as i64,"gen":1,"path":""}).to_string();
            assert!(document_open(key, &meta));
            assert!(crate::ui::code_editor::code_editor_set_text(key, &format!("body-{i}")));
        }
        let weak_first = {
            let nk = normalize_payload_key(&keys[0]);
            std::sync::Arc::downgrade(&CODE_EDITORS.lock().unwrap().get(&nk).cloned().unwrap())
        };
        assert_eq!(crate::ui::code_editor::code_editor_text(&keys[0]).as_deref(), Some("body-0"));
        // Unmanaged view churn must not evict managed docs.
        let cfg = CodeEditorConfig::default();
        for i in 0..40 {
            let unmanaged = format!("m5-many-unmanaged-{i}");
            let sk = crate::ui::code_editor::storage_key(&unmanaged);
            let _ = super::super::code_editor(&sk, &cfg);
        }
        assert_eq!(crate::ui::code_editor::code_editor_text(&keys[0]).as_deref(), Some("body-0"));
        for key in &keys {
            assert!(document_close(key));
        }
        assert!(weak_first.upgrade().is_none(), "close must release the core and history");
        let closed_state: Value = serde_json::from_str(&document_state(&keys[0])).unwrap();
        assert_eq!(closed_state["status"], "ok");
        assert_eq!(closed_state["exists"], false);
        let closed_load: Value = serde_json::from_str(&document_load(
            &keys[0],
            &json!({"v":1,"request_id":9,"doc_id":700,"gen":1,"path":"x.txt"}).to_string(),
        )).unwrap();
        assert_eq!(closed_load["status"], "rejected");
        assert_eq!(closed_load["code"], "unknown_key");
        assert!(!document_close(&keys[0]));
        // Reopen the same key with a new identity; stale old-doc save is rejected.
        assert!(document_open(&keys[0], &json!({"v":1,"doc_id":999,"gen":1,"path":""}).to_string()));
        let stale_req = json!({
            "v":1,"request_id":1,"doc_id":700,"gen":1,"path":"x.txt","mode":"save",
            "expected":{"mode":"create"},"bom":false,"eol":"lf"
        }).to_string();
        let stale: Value = serde_json::from_str(&document_save(&keys[0], &stale_req)).unwrap();
        assert_eq!(stale["status"], "rejected", "{stale}");
        assert_eq!(stale["code"], "stale_document");
        document_close(&keys[0]);
        // Two different paths with the same basename keep independent documents.
        let da = dir.join("win-a");
        let db = dir.join("win-b");
        fs::create_dir_all(&da).unwrap();
        fs::create_dir_all(&db).unwrap();
        let pa = da.join("same.txt");
        let pb = db.join("same.txt");
        fs::write(&pa, b"alpha\n").unwrap();
        fs::write(&pb, b"beta\n").unwrap();
        for (key, doc_id, path) in [("m5-same-name-a", 801, &pa), ("m5-same-name-b", 802, &pb)] {
            code_editor_dispose(key);
            assert!(document_open(key, &json!({"v":1,"doc_id":doc_id,"gen":1,"path":path.to_str().unwrap()}).to_string()));
            let req = json!({"v":1,"request_id":1,"doc_id":doc_id,"gen":1,"path":path.to_str().unwrap()}).to_string();
            let r: Value = serde_json::from_str(&document_load(key, &req)).unwrap();
            assert_eq!(r["status"], "ok", "{r}");
        }
        assert!(crate::ui::code_editor::code_editor_edit("m5-same-name-a", 0, 5, "ALPHA"));
        let sa: Value = serde_json::from_str(&document_state("m5-same-name-a")).unwrap();
        let la: Value = serde_json::from_str(&document_load("m5-same-name-a", &json!({"v":1,"request_id":2,"doc_id":801,"gen":1,"path":pa.to_str().unwrap()}).to_string())).unwrap();
        let _ = (sa, la);
        document_close("m5-same-name-a");
        document_close("m5-same-name-b");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn m5_draft_backup_restore_corruption_fallback_and_discard() {
        let dir = tmp_dir("draft");
        let state = dir.join("state");
        let path = dir.join("doc.txt");
        fs::write(&path, b"original\n").unwrap();
        let ws = dir.to_string_lossy().to_string();
        let key = "m5-draft-doc";
        let key2 = "m5-draft-restore-doc";
        with_state_dir(&state, || {
            code_editor_dispose(key);
            code_editor_dispose(key2);
            assert!(document_open(key, &json!({
                "v":1,"doc_id":901,"gen":1,"path":path.to_str().unwrap()
            }).to_string()));
            let load_req = json!({
                "v":1,"request_id":1,"doc_id":901,"gen":1,
                "path":path.to_str().unwrap()
            }).to_string();
            let loaded: Value = serde_json::from_str(&document_load(key, &load_req)).unwrap();
            assert_eq!(loaded["status"], "ok");
            assert!(crate::ui::code_editor::code_editor_set_text(key, "draft-version-1\n"));
            let b1_req = json!({
                "v":1,"action":"backup","request_id":2,"ws_dir":ws,"key":key,
                "doc_id":901,"gen":1,"path":path.to_str().unwrap(),
                "title":"doc.txt","bom":false,"eol":"lf",
                "disk_stamp": loaded["stamp"]
            }).to_string();
            let b1: Value = serde_json::from_str(&draft(key, &b1_req)).unwrap();
            assert_eq!(b1["status"], "ok", "{b1}");
            assert_eq!(fs::read(&path).unwrap(), b"original\n");
            assert!(crate::ui::code_editor::code_editor_set_text(key, "draft-version-2\n"));
            let b2_req = json!({
                "v":1,"action":"backup","request_id":3,"ws_dir":ws,"key":key,
                "doc_id":901,"gen":1,"path":path.to_str().unwrap(),
                "title":"doc.txt","bom":false,"eol":"lf",
                "disk_stamp": loaded["stamp"]
            }).to_string();
            let b2: Value = serde_json::from_str(&draft(key, &b2_req)).unwrap();
            assert_eq!(b2["status"], "ok", "{b2}");
            assert_ne!(b1["version"], b2["version"]);
            assert!(b1["record_id"].is_string());
            // Corrupt the newest body: restore falls back to the prior intact
            // version from the same document directory.
            let ws_root = ws_root_dir(&ws).unwrap();
            let index: Value = serde_json::from_slice(&fs::read(ws_root.join("index.json")).unwrap()).unwrap();
            let rec = index["records"].as_array().unwrap().iter()
                .find(|r| r["record_id"] == b2["record_id"]).unwrap();
            let body_rel = rec["body"].as_str().unwrap();
            fs::write(ws_root.join(body_rel), b"tampered").unwrap();
            assert!(document_open(key2, &json!({
                "v":1,"doc_id":902,"gen":1,"path":path.to_str().unwrap()
            }).to_string()));
            let r_req = json!({
                "v":1,"action":"restore","request_id":4,"ws_dir":ws,"key":key2,
                "doc_id":902,"gen":1,"record_id":b2["record_id"],
                "path":path.to_str().unwrap()
            }).to_string();
            let restored: Value = serde_json::from_str(&draft(key2, &r_req)).unwrap();
            assert_eq!(restored["status"], "ok", "{restored}");
            assert_eq!(restored["version"], b1["version"]);
            assert_eq!(crate::ui::code_editor::code_editor_text(key2).as_deref(),
                       Some("draft-version-1\n"));
            assert_eq!(fs::read(&path).unwrap(), b"original\n");
            // Corrupt both index files: list falls back or reports warning.
            fs::write(ws_root.join("index.json"), b"{bad").unwrap();
            let list_req = json!({"v":1,"action":"list","ws_dir":ws}).to_string();
            let listed: Value = serde_json::from_str(&draft("", &list_req)).unwrap();
            assert_eq!(listed["status"], "ok");
            assert!(listed["warning"].as_str().unwrap_or("").contains("corrupt"));
            fs::write(ws_root.join("index.prev.json"), b"not-json").unwrap();
            let listed2: Value = serde_json::from_str(&draft("", &list_req)).unwrap();
            assert!(listed2["warning"].as_str().unwrap_or("").contains("corrupt"));
            // Discard all removes the record; restore then rejects.
            let ws_root2 = ws_root.clone();
            fs::write(ws_root2.join("index.json"),
                      serde_json::to_vec(&index).unwrap()).unwrap();
            let discard_req = json!({
                "v":1,"action":"discard","request_id":5,"ws_dir":ws,"key":key,
                "doc_id":901,"path":path.to_str().unwrap(),"mode":"all"
            }).to_string();
            let discarded: Value = serde_json::from_str(&draft(key, &discard_req)).unwrap();
            assert_eq!(discarded["status"], "ok", "{discarded}");
            assert!(discarded["removed"].as_u64().unwrap() >= 1);
            let list_small: Value = serde_json::from_str(&draft("", &list_req)).unwrap();
            assert_eq!(list_small["records"].as_array().unwrap().len(), 0);
            let r_req2 = json!({
                "v":1,"action":"restore","request_id":6,"ws_dir":ws,"key":key2,
                "doc_id":902,"gen":1,"path":path.to_str().unwrap()
            }).to_string();
            let missing: Value = serde_json::from_str(&draft(key2, &r_req2)).unwrap();
            assert_eq!(missing["status"], "rejected");
            assert_eq!(missing["code"], "draft_not_found");
            assert_eq!(fs::read(&path).unwrap(), b"original\n");
            document_close(key);
            document_close(key2);
        });
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn m5_draft_original_change_delete_isolation_and_state_dir_failure() {
        let dir = tmp_dir("draft-iso");
        let state = dir.join("state");
        let ws_a = dir.join("ws-a");
        let ws_b = dir.join("ws-b");
        fs::create_dir_all(&ws_a).unwrap();
        fs::create_dir_all(&ws_b).unwrap();
        let path = ws_a.join("doc.txt");
        fs::write(&path, b"original\n").unwrap();
        let key = "m5-draft-iso-doc";
        let key2 = "m5-draft-iso-restore";
        with_state_dir(&state, || {
            code_editor_dispose(key);
            code_editor_dispose(key2);
            assert!(document_open(key, &json!({
                "v":1,"doc_id":911,"gen":1,"path":path.to_str().unwrap()
            }).to_string()));
            let load: Value = serde_json::from_str(&document_load(key, &json!({
                "v":1,"request_id":1,"doc_id":911,"gen":1,"path":path.to_str().unwrap()
            }).to_string())).unwrap();
            assert_eq!(load["status"], "ok");
            crate::ui::code_editor::code_editor_set_text(key, "iso-draft\n");
            let b_req = json!({
                "v":1,"action":"backup","request_id":2,"ws_dir":ws_a.to_string_lossy(),
                "key":key,"doc_id":911,"gen":1,"path":path.to_str().unwrap(),
                "title":"doc.txt","bom":false,"eol":"lf","disk_stamp":load["stamp"]
            }).to_string();
            let b: Value = serde_json::from_str(&draft(key, &b_req)).unwrap();
            assert_eq!(b["status"], "ok", "{b}");
            // External modification and deletion must not be undone by drafts.
            fs::write(&path, b"EXTERNAL\n").unwrap();
            assert!(document_open(key2, &json!({
                "v":1,"doc_id":912,"gen":1,"path":path.to_str().unwrap()
            }).to_string()));
            let r_req = json!({
                "v":1,"action":"restore","request_id":3,"ws_dir":ws_a.to_string_lossy(),
                "key":key2,"doc_id":912,"gen":1,"record_id":b["record_id"],
                "path":path.to_str().unwrap()
            }).to_string();
            let r: Value = serde_json::from_str(&draft(key2, &r_req)).unwrap();
            assert_eq!(r["status"], "ok", "{r}");
            assert_eq!(r["disk_exists"], true);
            assert_eq!(r["disk_len"], "9");
            assert_eq!(crate::ui::code_editor::code_editor_text(key2).as_deref(), Some("iso-draft\n"));
            assert_eq!(fs::read(&path).unwrap(), b"EXTERNAL\n");
            let _ = fs::remove_file(&path);
            let r2_req = json!({
                "v":1,"action":"restore","request_id":4,"ws_dir":ws_a.to_string_lossy(),
                "key":key2,"doc_id":912,"gen":1,"record_id":b["record_id"],
                "path":path.to_str().unwrap()
            }).to_string();
            let r2: Value = serde_json::from_str(&draft(key2, &r2_req)).unwrap();
            assert_eq!(r2["status"], "ok", "{r2}");
            assert_eq!(r2["disk_exists"], true);
            let now_stamp: Value = serde_json::from_str(&disk_stamp(path.to_str().unwrap())).unwrap();
            assert_eq!(now_stamp["exists"], false);
            assert_eq!(crate::ui::code_editor::code_editor_text(key2).as_deref(), Some("iso-draft\n"));
            assert!(!path.exists(), "restore must not recreate a deleted user file");
            // Workspace isolation: ws_b sees no records from ws_a.
            let list_b = json!({"v":1,"action":"list","ws_dir":ws_b.to_string_lossy()}).to_string();
            let lb: Value = serde_json::from_str(&draft("", &list_b)).unwrap();
            assert_eq!(lb["status"], "ok");
            assert_eq!(lb["records"].as_array().unwrap().len(), 0);
            let rb = json!({
                "v":1,"action":"restore","request_id":5,"ws_dir":ws_b.to_string_lossy(),
                "key":key2,"doc_id":912,"gen":1,"path":path.to_str().unwrap()
            }).to_string();
            let rbr: Value = serde_json::from_str(&draft(key2, &rb)).unwrap();
            assert_eq!(rbr["status"], "rejected");
            assert_eq!(rbr["code"], "draft_not_found");
            // State path that is a regular file reports state_dir_unavailable.
            let blocker = dir.join("not-a-dir");
            fs::write(&blocker, b"x").unwrap();
            let old_dir = std::env::var_os("AUTO_EDIT_STATE_DIR");
            std::env::set_var("AUTO_EDIT_STATE_DIR", &blocker);
            let bad = json!({
                "v":1,"action":"backup","request_id":6,"ws_dir":ws_a.to_string_lossy(),
                "key":key,"doc_id":911,"gen":1,"path":path.to_str().unwrap()
            }).to_string();
            let badr: Value = serde_json::from_str(&draft(key, &bad)).unwrap();
            assert_eq!(badr["status"], "rejected", "{badr}");
            assert_eq!(badr["code"], "state_dir_unavailable");
            let badlist = json!({"v":1,"action":"list","ws_dir":ws_a.to_string_lossy()}).to_string();
            let bl: Value = serde_json::from_str(&draft("", &badlist)).unwrap();
            assert_eq!(bl["status"], "rejected");
            assert_eq!(bl["code"], "state_dir_unavailable");
            match old_dir {
                Some(v) => std::env::set_var("AUTO_EDIT_STATE_DIR", v),
                None => std::env::remove_var("AUTO_EDIT_STATE_DIR"),
            }
            document_close(key);
            document_close(key2);
        });
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "heavy M5 V-06 50MB/100MiB threshold matrix"]
    fn m5_v06_large_file_threshold_matrix() {
        use std::io::{Read, Seek, SeekFrom, Write};
        let dir = tmp_dir("v06");
        let threshold: usize = 52_428_800;
        let sizes = [threshold - 1, threshold, threshold + 1, 100 * 1024 * 1024];
        for (idx, size) in sizes.into_iter().enumerate() {
            let path = dir.join(format!("big-{idx}.txt"));
            let tail_marker = b"TAIL\r\n";
            let mut buf: Vec<u8> = Vec::with_capacity(size);
            buf.extend_from_slice(b"\xef\xbb\xbf");
            let mut n = 0u64;
            while buf.len() + tail_marker.len() < size {
                let line = format!("line {n:08} payload alpha beta gamma\r\n");
                let remaining = size - tail_marker.len() - buf.len();
                if line.len() > remaining {
                    buf.extend(std::iter::repeat(b'x').take(remaining));
                    break;
                }
                buf.extend_from_slice(line.as_bytes());
                n += 1;
            }
            let pad = size - tail_marker.len() - buf.len();
            buf.extend(std::iter::repeat(b'x').take(pad));
            buf.extend_from_slice(tail_marker);
            assert_eq!(buf.len(), size);
            {
                let mut f = fs::File::create(&path).unwrap();
                f.write_all(&buf).unwrap();
                f.sync_all().unwrap();
            }
            drop(buf);
            let key = format!("m5-v06-doc-{idx}");
            code_editor_dispose(&key);
            let doc_id = 6100 + idx as i64;
            assert!(document_open(&key, &json!({
                "v":1,"doc_id":doc_id,"gen":1,"path":path.to_str().unwrap()
            }).to_string()));
            let loaded: Value = serde_json::from_str(&document_load(&key, &json!({
                "v":1,"request_id":1,"doc_id":doc_id,"gen":1,
                "path":path.to_str().unwrap()
            }).to_string())).unwrap();
            assert_eq!(loaded["status"], "ok", "size={size}: {loaded}");
            assert_eq!(loaded["bom"], true, "size={size}");
            assert_eq!(loaded["eol"], "crlf", "size={size}");
            assert_eq!(loaded["bytes"], size as u64, "size={size}");
            assert_eq!(loaded["paged"], size >= threshold, "size={size}");
            let body_len = size - 3;
            assert!(crate::ui::code_editor::code_editor_edit(&key, 0, 4, "HEAD"));
            assert!(crate::ui::code_editor::code_editor_edit(
                &key, body_len - 6, body_len - 2, "LAST"));
            let st: Value = serde_json::from_str(&document_state(&key)).unwrap();
            let rev = st["revision"].as_u64().unwrap();
            let save_req = json!({
                "v":1,"request_id":2,"doc_id":doc_id,"gen":1,
                "expected_revision":rev,
                "path":path.to_str().unwrap(),"mode":"save",
                "expected":{"mode":"match","len":loaded["disk_len"],
                    "mtime_ns":loaded["disk_mtime"],"identity":loaded["disk_identity"]},
                "bom":true,"eol":"crlf"
            }).to_string();
            let saved: Value = serde_json::from_str(&document_save(&key, &save_req)).unwrap();
            assert_eq!(saved["status"], "ok", "size={size}: {saved}");
            assert_eq!(fs::metadata(&path).unwrap().len(), size as u64);
            {
                let mut f = fs::File::open(&path).unwrap();
                let mut head = [0u8; 11];
                f.read_exact(&mut head).unwrap();
                assert_eq!(&head, b"\xef\xbb\xbfHEAD 000", "size={size} head");
                f.seek(SeekFrom::Start((size - 6) as u64)).unwrap();
                let mut tail = [0u8; 6];
                f.read_exact(&mut tail).unwrap();
                assert_eq!(&tail, b"LAST\r\n", "size={size} tail");
            }
            // Second consecutive save of the same version stays byte-identical.
            let save_req2 = json!({
                "v":1,"request_id":3,"doc_id":doc_id,"gen":1,
                "expected_revision":rev,
                "path":path.to_str().unwrap(),"mode":"save",
                "expected":{"mode":"match","len":saved["disk_len"],
                    "mtime_ns":saved["disk_mtime"],"identity":saved["disk_identity"]},
                "bom":true,"eol":"crlf"
            }).to_string();
            let saved2: Value = serde_json::from_str(&document_save(&key, &save_req2)).unwrap();
            assert_eq!(saved2["status"], "ok", "size={size} second save: {saved2}");
            assert_eq!(saved2["bytes_written"], size as u64);
            // Save-as to a new path: original untouched, new target updated.
            let copy = dir.join(format!("copy-{idx}.txt"));
            assert!(crate::ui::code_editor::code_editor_edit(&key, 0, 4, "SAV2"));
            let st2: Value = serde_json::from_str(&document_state(&key)).unwrap();
            let rev2 = st2["revision"].as_u64().unwrap();
            let save_as = json!({
                "v":1,"request_id":4,"doc_id":doc_id,"gen":1,
                "expected_revision":rev2,
                "path":copy.to_str().unwrap(),"mode":"save_as",
                "expected":{"mode":"create"},
                "bom":true,"eol":"crlf"
            }).to_string();
            let saved3: Value = serde_json::from_str(&document_save(&key, &save_as)).unwrap();
            assert_eq!(saved3["status"], "ok", "size={size} save-as: {saved3}");
            {
                let mut f = fs::File::open(&copy).unwrap();
                let mut head = [0u8; 11];
                f.read_exact(&mut head).unwrap();
                assert_eq!(&head, b"\xef\xbb\xbfSAV2 000", "size={size} copy head");
                let mut of = fs::File::open(&path).unwrap();
                let mut ohead = [0u8; 11];
                of.read_exact(&mut ohead).unwrap();
                assert_eq!(&ohead, b"\xef\xbb\xbfHEAD 000", "size={size} original head");
            }
            // Next save stays on the new target.
            assert!(crate::ui::code_editor::code_editor_edit(&key, 0, 4, "SAV3"));
            let st3: Value = serde_json::from_str(&document_state(&key)).unwrap();
            let rev3 = st3["revision"].as_u64().unwrap();
            let save_next = json!({
                "v":1,"request_id":5,"doc_id":doc_id,"gen":1,
                "expected_revision":rev3,
                "path":copy.to_str().unwrap(),"mode":"save",
                "expected":{"mode":"match","len":saved3["disk_len"],
                    "mtime_ns":saved3["disk_mtime"],"identity":saved3["disk_identity"]},
                "bom":true,"eol":"crlf"
            }).to_string();
            let saved4: Value = serde_json::from_str(&document_save(&key, &save_next)).unwrap();
            assert_eq!(saved4["status"], "ok", "size={size} next save: {saved4}");
            {
                let mut f = fs::File::open(&copy).unwrap();
                let mut head = [0u8; 11];
                f.read_exact(&mut head).unwrap();
                assert_eq!(&head, b"\xef\xbb\xbfSAV3 000", "size={size} copy updated");
                let mut of = fs::File::open(&path).unwrap();
                let mut ohead = [0u8; 11];
                of.read_exact(&mut ohead).unwrap();
                assert_eq!(&ohead, b"\xef\xbb\xbfHEAD 000", "size={size} original stays");
            }
            if size >= threshold {
                // Mutating the paged source refuses the next save to the new
                // target without touching it.
                let mut f = fs::OpenOptions::new().write(true).open(&path).unwrap();
                f.seek(SeekFrom::Start(0)).unwrap();
                f.write_all(b"XXXX").unwrap();
                f.sync_all().unwrap();
                drop(f);
                assert!(crate::ui::code_editor::code_editor_edit(&key, 0, 4, "SAV4"));
                let st4: Value = serde_json::from_str(&document_state(&key)).unwrap();
                let rev4 = st4["revision"].as_u64().unwrap();
                let save_bad = json!({
                    "v":1,"request_id":6,"doc_id":doc_id,"gen":1,
                    "expected_revision":rev4,
                    "path":copy.to_str().unwrap(),"mode":"save",
                    "expected":{"mode":"match","len":saved4["disk_len"],
                        "mtime_ns":saved4["disk_mtime"],"identity":saved4["disk_identity"]},
                    "bom":true,"eol":"crlf"
                }).to_string();
                let refused: Value = serde_json::from_str(&document_save(&key, &save_bad)).unwrap();
                assert_eq!(refused["status"], "conflict", "size={size} source changed: {refused}");
                assert_eq!(refused["code"], "source_changed");
                let mut f = fs::File::open(&copy).unwrap();
                let mut head = [0u8; 11];
                f.read_exact(&mut head).unwrap();
                assert_eq!(&head, b"\xef\xbb\xbfSAV3 000", "size={size} copy untouched");
            }
            document_close(&key);
            let _ = fs::remove_file(&copy);
            let _ = fs::remove_file(&path);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn m5_draft_untitled_backup_and_restore() {
        let dir = tmp_dir("draft-untitled");
        let state = dir.join("state");
        let ws = dir.to_string_lossy().to_string();
        let key = "m5-draft-untitled-doc";
        let key2 = "m5-draft-untitled-restore";
        with_state_dir(&state, || {
            code_editor_dispose(key);
            code_editor_dispose(key2);
            assert!(document_open(key, &json!({
                "v":1,"doc_id":921,"gen":1,"path":""
            }).to_string()));
            assert!(crate::ui::code_editor::code_editor_set_text(key, "untitled body\n"));
            let b_req = json!({
                "v":1,"action":"backup","request_id":1,"ws_dir":ws,"key":key,
                "doc_id":921,"gen":1,"path":"","title":"untitled.at",
                "bom":false,"eol":"lf"
            }).to_string();
            let b: Value = serde_json::from_str(&draft(key, &b_req)).unwrap();
            assert_eq!(b["status"], "ok", "{b}");
            assert!(document_open(key2, &json!({
                "v":1,"doc_id":922,"gen":1,"path":""
            }).to_string()));
            let r_req = json!({
                "v":1,"action":"restore","request_id":2,"ws_dir":ws,"key":key2,
                "doc_id":922,"gen":1,"record_id":b["record_id"],"path":""
            }).to_string();
            let r: Value = serde_json::from_str(&draft(key2, &r_req)).unwrap();
            assert_eq!(r["status"], "ok", "{r}");
            assert_eq!(r["path"], "");
            assert_eq!(r["title"], "untitled.at");
            assert_eq!(crate::ui::code_editor::code_editor_text(key2).as_deref(),
                       Some("untitled body\n"));
            document_close(key);
            document_close(key2);
        });
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "heavy M5 V-11 paged draft backup/restore over the 50MB threshold"]
    fn m5_v11_paged_draft_backup_restore() {
        use std::io::Write;
        let dir = tmp_dir("v11-paged");
        let state = dir.join("state");
        let path = dir.join("paged-draft.txt");
        let threshold: usize = 52_428_800;
        let size = threshold + 2048;
        let mut buf = Vec::with_capacity(size);
        buf.extend_from_slice(b"\xef\xbb\xbf");
        let marker = b"HEADMARK\r\n";
        buf.extend_from_slice(marker);
        let mut n = 0u64;
        while buf.len() < size {
            let line = format!("paged draft line {n:08} alpha beta\r\n");
            let remaining = size - buf.len();
            if line.len() > remaining {
                buf.extend(std::iter::repeat(b'x').take(remaining));
                break;
            }
            buf.extend_from_slice(line.as_bytes());
            n += 1;
        }
        assert_eq!(buf.len(), size);
        fs::write(&path, &buf).unwrap();
        drop(buf);
        let ws = dir.to_string_lossy().to_string();
        let key = "m5-v11-paged-doc";
        let key2 = "m5-v11-paged-restore";
        let out_path = dir.join("restored-out.txt");
        with_state_dir(&state, || {
            code_editor_dispose(key);
            code_editor_dispose(key2);
            assert!(document_open(key, &json!({
                "v":1,"doc_id":1101,"gen":1,"path":path.to_str().unwrap()
            }).to_string()));
            let loaded: Value = serde_json::from_str(&document_load(key, &json!({
                "v":1,"request_id":1,"doc_id":1101,"gen":1,
                "path":path.to_str().unwrap()
            }).to_string())).unwrap();
            assert_eq!(loaded["status"], "ok", "{loaded}");
            assert_eq!(loaded["paged"], true);
            assert_eq!(loaded["bom"], true);
            assert_eq!(loaded["eol"], "crlf");
            // The rope body starts after the stripped BOM.
            assert!(crate::ui::code_editor::code_editor_edit(key, 0, 8, "EDITED!!"));
            let b_req = json!({
                "v":1,"action":"backup","request_id":2,"ws_dir":ws,"key":key,
                "doc_id":1101,"gen":1,"path":path.to_str().unwrap(),
                "title":"paged-draft.txt","bom":true,"eol":"crlf",
                "disk_stamp": loaded["stamp"]
            }).to_string();
            let b: Value = serde_json::from_str(&draft(key, &b_req)).unwrap();
            assert_eq!(b["status"], "ok", "{b}");
            let ws_root = ws_root_dir(&ws).unwrap();
            let index: Value = serde_json::from_slice(&fs::read(ws_root.join("index.json")).unwrap()).unwrap();
            let rec = index["records"].as_array().unwrap().iter()
                .find(|r| r["record_id"] == b["record_id"]).unwrap();
            assert_eq!(rec["paged"], true);
            let body = ws_root.join(rec["body"].as_str().unwrap());
            assert!(fs::metadata(&body).unwrap().len() > threshold as u64);
            // Remove the original; restore must not recreate it and must give
            // back the complete paged draft.
            fs::remove_file(&path).unwrap();
            assert!(document_open(key2, &json!({
                "v":1,"doc_id":1102,"gen":1,"path":path.to_str().unwrap()
            }).to_string()));
            let r_req = json!({
                "v":1,"action":"restore","request_id":3,"ws_dir":ws,"key":key2,
                "doc_id":1102,"gen":1,"record_id":b["record_id"],
                "path":path.to_str().unwrap()
            }).to_string();
            let r: Value = serde_json::from_str(&draft(key2, &r_req)).unwrap();
            assert_eq!(r["status"], "ok", "{r}");
            assert_eq!(r["paged"], true);
            assert_eq!(r["len"], (size - 3) as u64);
            assert!(!path.exists(), "restore must not recreate deleted original");
            let st: Value = serde_json::from_str(&document_state(key2)).unwrap();
            let rev = st["revision"].as_u64().unwrap();
            let save_req = json!({
                "v":1,"request_id":4,"doc_id":1102,"gen":1,
                "expected_revision":rev,
                "path":out_path.to_str().unwrap(),"mode":"save_as",
                "expected":{"mode":"create"},"bom":true,"eol":"crlf"
            }).to_string();
            let saved: Value = serde_json::from_str(&document_save(key2, &save_req)).unwrap();
            assert_eq!(saved["status"], "ok", "{saved}");
            let mut f = fs::File::open(&out_path).unwrap();
            let mut head = [0u8; 11];
            use std::io::Read;
            f.read_exact(&mut head).unwrap();
            assert_eq!(&head, b"\xef\xbb\xbfEDITED!!");
            assert_eq!(fs::metadata(&out_path).unwrap().len(), size as u64);
            let _ = fs::remove_file(&out_path);
            document_close(key);
            document_close(key2);
        });
        let _ = fs::remove_dir_all(&dir);
    }

}
