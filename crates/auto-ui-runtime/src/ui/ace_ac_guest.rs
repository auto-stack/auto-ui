//! PLAN-1097 T-02 / PLAN-1161: the AC guest backend of the Node desktop bridge.
//!
//! The AV arm interprets a component program. This arm runs the SAME source
//! as AC machine code: a loadable module (`<stem>.acmod.dll` + its receipt,
//! built by `ace-native build-module`) is loaded into the process, every
//! instance gets its own mapped copy (one file per instance — the same path
//! maps one module and so one state, see `acmod_load`), a handler is called
//! for each event, and state and texts are read back from the machine.
//!
//! What this arm does NOT do: anything about windows, sessions, generations
//! or UI submission. Those stay in `ace_node_desktop` exactly as the AV arm
//! uses them; this type only answers the three engine questions (mount,
//! read, dispatch) from machine code.
//!
//! Evidence surface: `machine_dispatches` counts the handler calls that
//! really reached machine code, so a host that filled state from anywhere
//! else cannot pass as this arm.

use super::ace_state_bridge::{AceStateValue, DispatchOutcome};
use ace_av::age_component::InitialValue;
use ace_native::acmod_host::HostTable;
use ace_native::acmod_load::{self, Receipt, StateRoot};

use super::ace_ac_host::{
    admit_services, host_table_call, AcHostProvider, HostCompletion, HostFailure, HostRuntime,
    Replay,
};
use super::ace_state_bridge::DropReason;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Whether the module must be the build of the source the bridge was
/// handed. The receipt carries the source's SHA-256; `Require` refuses a
/// module built from any other source, so a stale pair in the module
/// directory can never run behind a view parsed from a newer source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceBinding {
    Require,
    /// Test-only: lets a case pair a module with a different source on
    /// purpose, to show that state comes from the module.
    Any,
}

/// `AUTO_UI_ENGINE=ac` selects this arm when a bridge is loaded through
/// `NodeDesktopBridge::load*`.
pub const ENGINE_AC: &str = "ac";

/// Directory holding the source pair `<stem>.acmod.dll` / `.acmod.json` for
/// `load`. Absent: the pair is built from the source (needs a prepared text
/// runtime, `ACE_TEXT_RUNTIME_LIB`).
pub const MODULE_DIR_ENV: &str = "AUTO_UI_ACMOD_DIR";

const CAPABILITIES: [&str; 6] = [
    "ac.runtime.text.v1",
    "json.value/1",
    "ac.source.page-only-type-bridge/1",
    // PLAN-1172: the host services a module may name. Admission here only
    // lets the code compile; whether an instance may CALL them is decided
    // per host grant when the table is bound (`set_host_provider`).
    "http.client/1",
    "widget.editor/1",
    "widget.host/1",
];

static COPY_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn engine_selected() -> bool {
    std::env::var("AUTO_UI_ENGINE").as_deref() == Ok(ENGINE_AC)
}

/// One mapped module copy. The loader's handle is a raw OS module handle:
/// it is process-wide, and the bridge reaches it only under the bridge's
/// write lock, one thread at a time.
struct Mapped {
    path: PathBuf,
    module: std::mem::ManuallyDrop<acmod_load::LoadedModule>,
}

// Safety: the OS module handle is process-wide and every entry point is
// reached only under the bridge's write lock, one thread at a time. The
// `Sync` impl holds ONLY for that discipline: reading a text mutates the
// guest heap through `&self`, so two threads sharing a `Mapped` without
// the lock could interleave guest allocations.
unsafe impl Send for Mapped {}
unsafe impl Sync for Mapped {}

impl std::ops::Deref for Mapped {
    type Target = acmod_load::LoadedModule;

    fn deref(&self) -> &Self::Target {
        &self.module
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        // Unmap first: Windows refuses to delete a mapped image.
        // Safety: `module` is dropped exactly once, here.
        unsafe { std::mem::ManuallyDrop::drop(&mut self.module) };
        let _ = std::fs::remove_file(&self.path);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Init,
    Seed,
    Handler,
    Text,
}

struct Entry {
    kind: Kind,
    symbol: String,
    msg: Option<String>,
    params: Vec<String>,
    result: Vec<String>,
    thunk: Option<String>,
    record_param: Option<Vec<ace_native::acmod_load::RecordParamFieldReceipt>>,
}

impl Entry {
    /// Whether the entry has a frame the host can call: one `i32` result and
    /// no more than three `i32` parameters (a `bool`/`char`/`i8`/`u8`/`u32`/
    /// `f32` payload crosses on the same word). A `Str` payload is a borrowed
    /// pair whose ownership rules the host does not take on yet.
    fn is_callable(&self) -> bool {
        self.result == ["i32"]
            && self.params.len() <= 3
            && self.params.iter().all(|param| param == "i32")
    }
}

struct Cell {
    name: String,
    spelling: String,
    symbol: String,
    width: u64,
    /// A list cell's element shape (PLAN-1167 T-02); None for scalar/str cells.
    element: Option<ListElement>,
    /// PLAN-1190: a record state cell's serialized read-back shape; None for
    /// non-record cells.
    record: Option<RecordCell>,
}

/// PLAN-1190: one record state cell's serialized host read-back descriptor.
#[derive(Clone, Debug)]
struct RecordCell {
    record_size: u64,
    fields: Vec<ElementField>,
    symbol: String,
}

/// One list element's read-back shape.
#[derive(Clone, Debug)]
struct ListElement {
    kind: ListElemKind,
    /// The element's source type (`int`/`bool`/`float`/`f64`/`str`).
    type_name: String,
    width: u64,
    /// Record elements: the record image size in the packed answer.
    record_size: u64,
    /// Record elements: the field descriptors, in declaration order.
    fields: Vec<ElementField>,
    /// The per-element frame export.
    symbol: String,
}

/// One field of a record list element (PLAN-1167 T-02b).
#[derive(Clone, Debug)]
struct ElementField {
    name: String,
    kind: ListElemKind,
    /// The field's source type, so the value form matches the scalar path.
    type_name: String,
    /// Carrier width for a scalar field (0 for `str`).
    width: u64,
    /// Offset of the field in the packed record image.
    offset: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListElemKind {
    Scalar,
    Str,
    Record,
    /// PLAN-1175: `Dyn` / `Object` list elements serialize as JSON UTF-8 in
    /// `acmod.list.<n>.elem.v1` and decode to typed `AceStateValue` leaves.
    Dyn,
    Object,
    /// PLAN-1190: a nested `List<T>` field of a record element answers
    /// (u32 LE length, JSON UTF-8) in the record's trailing section and
    /// decodes to an `AceStateValue::List`.
    List,
}

/// Whether the host can read one cell back: `bool`/integer/`float` cells ride
/// four bytes, `double`/`f64` eight, `str` the owned (ptr, len) pair. The
/// receipt spells the source type, so the width names the carrier family and
/// the spelling picks the value.
fn cell_readable(width: u64, spelling: &str) -> bool {
    match width {
        4 => matches!(
            spelling,
            "bool" | "int" | "i32" | "u32" | "i8" | "u8" | "char" | "float" | "f32"
        ),
        8 => matches!(spelling, "double" | "f64"),
        16 => matches!(spelling, "str" | "Str" | "text"),
        _ => false,
    }
}

/// The state value of one scalar cell, read from its machine word (`width`
/// bytes, zero-extended).
fn scalar_value(cell: &Cell, word: u64) -> AceStateValue {
    match (cell.width, cell.spelling.as_str()) {
        (4, "bool") => AceStateValue::Bool((word as u32) != 0),
        (4, "float" | "f32") => AceStateValue::F32(f32::from_bits(word as u32)),
        (4, _) => AceStateValue::Int(word as u32 as i32),
        (8, "i64") => AceStateValue::I64(word as i64),
        (8, "u64") => AceStateValue::U64(word),
        _ => AceStateValue::F64(f64::from_bits(word)),
    }
}

/// PLAN-1167 D-1167-05: the AV component Tick rule — a `.Tick` handler plus
/// an `interval` model cell means the host synthesizes a tick every 250 ms.
fn tick_interval(handlers: &[Entry], cells: &[Cell]) -> Option<u32> {
    let has_tick = handlers
        .iter()
        .any(|entry| entry.msg.as_deref() == Some("Tick"));
    let has_interval = cells.iter().any(|cell| cell.name == "interval");
    (has_tick && has_interval).then_some(250)
}

/// The support libraries the AC build links: the text runtime first, and the
/// in-process collections runtime when the host provides it (PLAN-1167: a
/// list-cell module links only the collections lib, which embeds the text
/// runtime — `acmod` picks the pair).
fn support_libs(runtime: &std::ffi::OsStr) -> Vec<PathBuf> {
    let mut libs = vec![PathBuf::from(runtime)];
    if let Some(collections) = std::env::var_os("ACE_COLLECTIONS_RUNTIME_INPROCESS_LIB") {
        libs.push(PathBuf::from(collections));
    }
    libs
}

/// PLAN-1165: how the engine keeps instance state.
enum StateMode {
    /// One mapped module copy per instance (the module's own data cells).
    Module,
    /// One module serving every instance through caller-owned state roots.
    Root,
}

/// The AC guest engine: one receipt, one mapped copy per instance in module
/// mode, or one module plus one state root per instance in root mode.
pub struct AcGuestEngine {
    fingerprint: String,
    init: Entry,
    handlers: Vec<Entry>,
    texts: Vec<String>,
    cells: Vec<Cell>,
    mode: StateMode,
    instances: Vec<Mapped>,
    /// Root mode: the one module every instance is served from.
    shared: Option<Mapped>,
    /// Root mode: one 8-aligned, zero-initialized state root per instance.
    roots: Vec<Vec<u64>>,
    /// Root mode: the receipt's state block (size/entries).
    state_root: Option<StateRoot>,
    /// Root mode: instances whose `init` failed (released and stopped).
    stopped: Vec<bool>,
    /// Package mode: the receipt's `modules[]` (key -> source sha256).
    receipt_units: std::collections::BTreeMap<String, String>,
    /// Handler calls that reached machine code.
    pub machine_dispatches: u64,
    /// PLAN-1172: the receipt's host binding (a module that touches a host
    /// service) and, once the host offered a provider, the bound runtime.
    host_receipt: Option<acmod_load::HostBinding>,
    host: Option<Box<HostRuntime>>,
    /// PLAN-1167 D-1167-05: the Tick synthesis interval — Some(250) when the
    /// module has a `Tick` handler and an `interval` model cell (the AV
    /// component rule), None otherwise.
    tick_interval_ms: Option<u32>,
}

impl AcGuestEngine {
    /// Load from the source pair in `module_dir`, else in `MODULE_DIR_ENV`,
    /// else build it from the source.
    pub fn load(
        src: &str,
        path: &str,
        instances: usize,
        module_dir: Option<&Path>,
        binding: SourceBinding,
    ) -> Result<Self, String> {
        match module_dir
            .map(Path::to_path_buf)
            .or_else(|| std::env::var_os(MODULE_DIR_ENV).map(PathBuf::from))
        {
            Some(dir) => Self::load_from(&dir, path, instances, binding, &sha256(src)),
            None => {
                let dir = super::ace_node_desktop::stable_ui980_root().join("acmod");
                let runtime = std::env::var_os("ACE_TEXT_RUNTIME_LIB").ok_or_else(|| {
                    format!(
                        "ace.desktop.ac-module: {MODULE_DIR_ENV} is not set and the module cannot be built: ACE_TEXT_RUNTIME_LIB is not set"
                    )
                })?;
                let stem = sanitize_module_stem(path)?;
                let build_path = if path.contains("::")
                    || Path::new(path)
                        .file_stem()
                        .is_some_and(|s| s.to_string_lossy().contains(':'))
                {
                    stem.as_str()
                } else {
                    path
                };
                // PLAN-1165 B-5: the in-process lane builds the state-root
                // module (one image, one state root per instance).
                ace_native::acmod::build_root(
                    src,
                    build_path,
                    ace_core::source::age_h0::LegacyWidgetAlias::Accept,
                    &CAPABILITIES
                        .iter()
                        .map(|c| c.to_string())
                        .collect::<Vec<_>>(),
                    &dir,
                    &support_libs(&runtime),
                )
                .map_err(|e| format!("ace.desktop.ac-module: build failed: {e}"))?;
                Self::load_from(&dir, path, instances, binding, &sha256(src))
            }
        }
    }

    /// PLAN-1166 T-05: load a **package** entry — the module is built from the
    /// entry module plus its `use` units through the package lane, then hosted
    /// exactly like a single-source root module.
    pub fn load_package(
        units: &[ace_core::source::packages::PackageModuleInput],
        entry: &str,
        instances: usize,
        module_dir: Option<&Path>,
        binding: SourceBinding,
    ) -> Result<Self, String> {
        let entry_unit = units
            .iter()
            .find(|unit| format!("{}::{}", unit.package, unit.id) == entry)
            .ok_or_else(|| {
                format!("ace.desktop.ac-module: entry module `{entry}` is not among the units")
            })?;
        let entry_sha = sha256(&entry_unit.source);
        let dir = module_dir
            .map(Path::to_path_buf)
            .unwrap_or_else(|| super::ace_node_desktop::stable_ui980_root().join("acmod"));
        let runtime = std::env::var_os("ACE_TEXT_RUNTIME_LIB").ok_or_else(|| {
            "ace.desktop.ac-module: ACE_TEXT_RUNTIME_LIB is not set; the package module cannot be built"
                .to_string()
        })?;
        ace_native::acmod::build_root_package(
            units,
            entry,
            ace_core::source::age_h0::LegacyWidgetAlias::Accept,
            &CAPABILITIES
                .iter()
                .map(|c| c.to_string())
                .chain(std::iter::once(
                    ace_core::source::packages::PACKAGES_CAPABILITY.to_string(),
                ))
                .collect::<Vec<_>>(),
            &dir,
            &support_libs(&runtime),
        )
        .map_err(|e| format!("ace.desktop.ac-module: package build failed: {e}"))?;
        let stem = entry.rsplit("::").next().unwrap_or(entry);
        let mut engine = Self::load_from(&dir, stem, instances, binding, &entry_sha)?;
        if binding == SourceBinding::Require {
            engine.verify_units(units)?;
        }
        Ok(engine)
    }

    /// The receipt's `modules[]` must describe exactly the units the bridge
    /// was handed: a module built against other package sources cannot pass as
    /// this one (a reload of an existing pair calls this explicitly).
    pub fn verify_units(
        &self,
        units: &[ace_core::source::packages::PackageModuleInput],
    ) -> Result<(), String> {
        let expected: std::collections::BTreeMap<String, String> = units
            .iter()
            .map(|unit| {
                (
                    format!("{}::{}", unit.package, unit.id),
                    sha256(&unit.source),
                )
            })
            .collect();
        for (key, sha_expected) in &expected {
            if let Some(actual) = self.receipt_units.get(key) {
                if actual != sha_expected {
                    return Err(format!(
                        "ace.desktop.ac-module: unit `{key}` was built from another source (receipt {actual}, bridge {sha_expected})"
                    ));
                }
            } else {
                return Err(format!(
                    "ace.desktop.ac-module: the receipt does not name unit `{key}`"
                ));
            }
        }
        Ok(())
    }

    /// Load from an existing pair. The pair is verified exactly as the
    /// loader verifies any module: a receipt that does not describe the
    /// module beside it is refused before anything is mapped.
    pub fn load_from(
        module_dir: &Path,
        path: &str,
        instances: usize,
        binding: SourceBinding,
        source_sha256: &str,
    ) -> Result<Self, String> {
        let stem = sanitize_module_stem(path)?;
        let dll = module_dir.join(format!("{stem}.acmod.dll"));
        let receipt_path = module_dir.join(format!("{stem}.acmod.json"));
        let json = std::fs::read_to_string(&receipt_path).map_err(|e| {
            format!(
                "ace.desktop.ac-module: read {}: {e}",
                receipt_path.display()
            )
        })?;
        let receipt: Receipt = acmod_load::parse_receipt(&json).map_err(|e| {
            format!(
                "ace.desktop.ac-module: receipt {} is refused: {e}",
                receipt_path.display()
            )
        })?;
        let value: serde_json::Value = serde_json::from_str(&json)
            .map_err(|e| format!("ace.desktop.ac-module: receipt is not JSON: {e}"))?;
        let fingerprint = value["module"]["sha256"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        if binding == SourceBinding::Require {
            let built_from = value["source_sha256"].as_str().unwrap_or_default();
            if built_from.is_empty() || !built_from.eq_ignore_ascii_case(source_sha256) {
                return Err(format!(
                    "ace.desktop.ac-module: the module was built from another source (receipt source_sha256 {}, the bridge was handed {}); rebuild the module",
                    sha256_placeholder(built_from),
                    sha256_placeholder(source_sha256)
                ));
            }
        }
        let mut init: Option<Entry> = None;
        let mut handlers = Vec::new();
        let mut texts = Vec::new();
        for (idx, row) in value["entries"].as_array().into_iter().flatten().enumerate() {
            let entry = Entry {
                kind: match row["kind"].as_str().unwrap_or("") {
                    "init" => Kind::Init,
                    "seed" => Kind::Seed,
                    "handler" => Kind::Handler,
                    _ => Kind::Text,
                },
                symbol: row["symbol"].as_str().unwrap_or_default().to_string(),
                msg: row["msg"].as_str().map(str::to_string),
                params: strings(row["params"].as_array()),
                result: strings(row["result"].as_array()),
                thunk: row["thunk"].as_str().map(str::to_string),
                record_param: receipt
                    .entries
                    .get(idx)
                    .and_then(|frame| frame.record_param.clone()),
            };
            match entry.kind {
                Kind::Init => {
                    if init.replace(entry).is_some() {
                        return Err(
                            "ace.desktop.ac-module: the receipt names more than one init entry"
                                .to_string(),
                        );
                    }
                }
                Kind::Seed => {}
                Kind::Handler => handlers.push(entry),
                Kind::Text => texts.push(entry.thunk.clone().ok_or_else(|| {
                    "ace.desktop.ac-module: a text leaf has no thunk".to_string()
                })?),
            }
        }
        let init = init
            .ok_or_else(|| "ace.desktop.ac-module: the receipt names no init entry".to_string())?;
        // PLAN-1165 B-5: root mode — one module serves every instance
        // through caller-owned state roots.
        if receipt.state_mode == acmod_load::STATE_MODE_ROOT {
            let state = receipt.state.clone().ok_or_else(|| {
                "ace.desktop.ac-module: root mode without a state block".to_string()
            })?;
            // Root-mode payload words: `i32` scalars plus the borrowed `Str`
            // pair `(i64 ptr, i32 len)`. PLAN-1167 D-1167-07: the first three
            // words ride the register shapes below; a longer payload takes the
            // uniform word view, so the cap is `ROOT_PAYLOAD_WORDS_MAX`.
            // PLAN-1190 (D-1174-02): the cap went from 7 to 16 words — Win64
            // passes the words past the fourth in 8-byte stack slots, so the
            // `u64` view stays exact and the module's frame is unchanged.
            let payload_ok = |tail: &[String]| -> bool {
                let mut words = 0usize;
                let mut index = 0usize;
                while index < tail.len() {
                    match tail[index].as_str() {
                        "i32" => {
                            words += 1;
                            index += 1;
                        }
                        "i64" if tail.get(index + 1).map(String::as_str) == Some("i32") => {
                            // A borrowed `Str` pair (ptr, len).
                            words += 2;
                            index += 2;
                        }
                        // A wide scalar (f64/i64/u64) rides one i64 word.
                        "i64" => {
                            words += 1;
                            index += 1;
                        }
                        _ => return false,
                    }
                }
                words <= ROOT_PAYLOAD_WORDS_MAX
            };
            let frame_ok = |entry: &Entry, payload: bool| -> bool {
                let _ = payload;
                entry.result == ["i32"]
                    && entry.params.starts_with(&["i64".to_string()])
                    && payload_ok(&entry.params[1..])
            };
            if !frame_ok(&init, false) {
                return Err(format!(
                    "ace.desktop.ac-module: init has frame ({:?}) -> {:?}, not (state) -> i32",
                    init.params, init.result
                ));
            }
            for handler in &handlers {
                if !frame_ok(handler, true) {
                    return Err(format!(
                        "ace.desktop.ac-module: handler `{}` has frame ({:?}) -> {:?}; this arm calls `(state, …) -> i32` with `i32`/`i64` words and borrowed `str` pairs, at most {} payload words",
                        handler.msg.clone().unwrap_or_default(),
                        handler.params,
                        handler.result,
                        ROOT_PAYLOAD_WORDS_MAX
                    ));
                }
            }
            let mut cells = Vec::new();
            for row in value["cells"].as_array().into_iter().flatten() {
                let width = row["width"].as_u64().unwrap_or(0);
                let spelling = row["type"].as_str().unwrap_or_default().to_string();
                let element = if let Some(elements) = row.get("elements") {
                    let kind = match elements["kind"].as_str().unwrap_or_default() {
                        "scalar" => ListElemKind::Scalar,
                        "str" => ListElemKind::Str,
                        "record" => ListElemKind::Record,
                        "dyn" => ListElemKind::Dyn,
                        "object" => ListElemKind::Object,
                        other => {
                            return Err(format!(
                                "ace.desktop.ac-module: state cell `{}` has `{other}` elements; the host value model carries scalar/str/record/dyn/object list elements only",
                                row["name"].as_str().unwrap_or_default()
                            ))
                        }
                    };
                    let symbol = row["element_entry"].as_str().unwrap_or_default();
                    if symbol.is_empty() {
                        return Err(format!(
                            "ace.desktop.ac-module: list cell `{}` names no element frame",
                            row["name"].as_str().unwrap_or_default()
                        ));
                    }
                    let fields = elements["fields"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|field| {
                            let kind = match field["kind"].as_str().unwrap_or_default() {
                                "str" => ListElemKind::Str,
                                "list" => ListElemKind::List,
                                _ => ListElemKind::Scalar,
                            };
                            ElementField {
                                name: field["name"].as_str().unwrap_or_default().to_string(),
                                kind,
                                type_name: field["type"].as_str().unwrap_or("int").to_string(),
                                width: field["width"].as_u64().unwrap_or(0),
                                offset: field["offset"].as_u64().unwrap_or(0),
                            }
                        })
                        .collect::<Vec<_>>();
                    if kind == ListElemKind::Record && fields.is_empty() {
                        return Err(format!(
                            "ace.desktop.ac-module: record list cell `{}` publishes no field descriptors",
                            row["name"].as_str().unwrap_or_default()
                        ));
                    }
                    Some(ListElement {
                        kind,
                        type_name: elements["type"].as_str().unwrap_or_default().to_string(),
                        width: elements["width"].as_u64().unwrap_or(0),
                        record_size: elements["record_size"].as_u64().unwrap_or(0),
                        fields,
                        symbol: symbol.to_string(),
                    })
                } else {
                    None
                };
                let record = if element.is_none() {
                    if let Some(rec) = row.get("record") {
                        let symbol = row["record_entry"].as_str().unwrap_or_default();
                        if symbol.is_empty() {
                            return Err(format!(
                                "ace.desktop.ac-module: record cell `{}` names no record frame",
                                row["name"].as_str().unwrap_or_default()
                            ));
                        }
                        let fields = rec["fields"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|field| {
                                let kind = match field["kind"].as_str().unwrap_or_default() {
                                    "str" => ListElemKind::Str,
                                    "list" => ListElemKind::List,
                                    _ => ListElemKind::Scalar,
                                };
                                ElementField {
                                    name: field["name"].as_str().unwrap_or_default().to_string(),
                                    kind,
                                    type_name: field["type"].as_str().unwrap_or("int").to_string(),
                                    width: field["width"].as_u64().unwrap_or(0),
                                    offset: field["offset"].as_u64().unwrap_or(0),
                                }
                            })
                            .collect::<Vec<_>>();
                        if fields.is_empty() {
                            return Err(format!(
                                "ace.desktop.ac-module: record cell `{}` publishes no field descriptors",
                                row["name"].as_str().unwrap_or_default()
                            ));
                        }
                        Some(RecordCell {
                            record_size: rec["record_size"].as_u64().unwrap_or(width),
                            fields,
                            symbol: symbol.to_string(),
                        })
                    } else {
                        None
                    }
                } else {
                    None
                };
                if element.is_none() && record.is_none() && !cell_readable(width, &spelling) {
                    return Err(format!(
                        "ace.desktop.ac-module: state cell `{}` (`{spelling}`, {width} bytes) has no host read-back in root mode",
                        row["name"].as_str().unwrap_or_default()
                    ));
                }
                cells.push(Cell {
                    name: row["name"].as_str().unwrap_or_default().to_string(),
                    spelling,
                    symbol: row["field_entry"]
                        .as_str()
                        .or_else(|| row["symbol"].as_str())
                        .unwrap_or_default()
                        .to_string(),
                    width,
                    element,
                    record,
                });
            }
            std::fs::create_dir_all(module_dir)
                .map_err(|e| format!("ace.desktop.ac-module: {e}"))?;
            sweep_stale_copies(module_dir, &stem);
            let mapped = map_copy(module_dir, &stem, 0, &dll, &receipt)?;
            let slots = (state.size as usize).div_ceil(8);
            let roots: Vec<Vec<u64>> = (0..instances).map(|_| vec![0u64; slots]).collect();
            let tick_interval_ms = tick_interval(&handlers, &cells);
            return Ok(Self {
                fingerprint,
                init,
                handlers,
                texts,
                cells,
                mode: StateMode::Root,
                instances: Vec::new(),
                shared: Some(mapped),
                roots,
                state_root: Some(state),
                stopped: vec![false; instances],
                receipt_units: parse_receipt_units(&value),
                machine_dispatches: 0,
                host_receipt: receipt.host.clone(),
                host: None,
                tick_interval_ms,
            });
        }

        // The host calls init and every handler as `() -> i32`; a module
        // whose frames differ is refused before it is mapped, never called
        // with a frame it does not have.
        // `run_init` calls init with no arguments, whatever the receipt says.
        if !init.is_callable() || !init.params.is_empty() {
            return Err(format!(
                "ace.desktop.ac-module: init has frame ({:?}) -> {:?}, not () -> i32",
                init.params, init.result
            ));
        }
        for handler in &handlers {
            if !handler.is_callable() {
                return Err(format!(
                    "ace.desktop.ac-module: handler `{}` has frame ({:?}) -> {:?}; this arm calls `() -> i32` and up to three `i32` parameters",
                    handler.msg.clone().unwrap_or_default(),
                    handler.params,
                    handler.result
                ));
            }
        }
        let mut cells = Vec::new();
        for row in value["cells"].as_array().into_iter().flatten() {
            let width = row["width"].as_u64().unwrap_or(0);
            let spelling = row["type"].as_str().unwrap_or_default().to_string();
            if !cell_readable(width, &spelling) {
                return Err(format!(
                    "ace.desktop.ac-module: state cell `{}` (`{spelling}`, {width} bytes) has no host read-back",
                    row["name"].as_str().unwrap_or_default()
                ));
            }
            cells.push(Cell {
                name: row["name"].as_str().unwrap_or_default().to_string(),
                spelling,
                symbol: row["symbol"].as_str().unwrap_or_default().to_string(),
                width,
                element: None,
                record: None,
            });
        }

        // One mapped copy per instance: the copy path is unique per load, so
        // two engines of one source in one process never share a module.
        std::fs::create_dir_all(module_dir).map_err(|e| format!("ace.desktop.ac-module: {e}"))?;
        // A process that exits without dropping its bridge leaves its copies
        // behind. Sweep this source's copies that belong to OTHER processes:
        // one still mapped by a live process cannot be deleted and is left
        // alone; our own are in use.
        sweep_stale_copies(module_dir, &stem);
        let mut mapped = Vec::with_capacity(instances);
        for instance in 0..instances {
            mapped.push(map_copy(module_dir, &stem, instance, &dll, &receipt)?);
        }
        let tick_interval_ms = tick_interval(&handlers, &cells);
        let engine = Self {
            fingerprint,
            init,
            handlers,
            texts,
            cells,
            mode: StateMode::Module,
            instances: mapped,
            shared: None,
            roots: Vec::new(),
            state_root: None,
            stopped: Vec::new(),
            receipt_units: std::collections::BTreeMap::new(),
            machine_dispatches: 0,
            host_receipt: None,
            host: None,
            tick_interval_ms,
        };
        Ok(engine)
    }

    /// Root mode: the instances a failed `init` stopped (released, zeroed).
    pub fn stopped_instances(&self) -> Vec<usize> {
        self.stopped
            .iter()
            .enumerate()
            .filter_map(|(index, stopped)| stopped.then_some(index))
            .collect()
    }

    /// The module's SHA-256, for the evidence record.
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// PLAN-1167 D-1167-05: the Tick synthesis interval (None = the module
    /// has no `.Tick` handler or no `interval` model cell).
    pub fn tick_interval_ms(&self) -> Option<u32> {
        self.tick_interval_ms
    }

    /// PLAN-1167 D-1167-05: the live instances the Tick pump targets
    /// (module mode: every mapped copy; root mode: every root whose init
    /// succeeded).
    pub fn live_identities(&self) -> Vec<String> {
        let count = match self.mode {
            StateMode::Module => self.instances.len(),
            StateMode::Root => self.roots.len(),
        };
        (0..count)
            .filter(|index| !self.stopped.get(*index).copied().unwrap_or(false))
            .map(|index| format!("i{index}"))
            .collect()
    }

    fn instance_index(&self, identity: &str) -> Result<usize, String> {
        let index = identity
            .strip_prefix('i')
            .and_then(|rest| rest.parse::<usize>().ok())
            .ok_or_else(|| format!("ace.desktop.ac-module: identity `{identity}`"))?;
        let count = match self.mode {
            StateMode::Module => self.instances.len(),
            StateMode::Root => self.roots.len(),
        };
        if index >= count {
            return Err(format!(
                "ace.desktop.ac-module: identity `{identity}` is beyond the {count} instance(s)"
            ));
        }
        Ok(index)
    }

    fn instance(&self, identity: &str) -> Result<&Mapped, String> {
        let index = self.instance_index(identity)?;
        match self.mode {
            StateMode::Module => Ok(&self.instances[index]),
            StateMode::Root => self
                .shared
                .as_ref()
                .ok_or_else(|| "ace.desktop.ac-module: no shared module".to_string()),
        }
    }

    /// Root mode: the instance's state root (the module writes into it).
    fn root_mut(&mut self, identity: &str) -> Result<(&Mapped, usize), String> {
        let index = self.instance_index(identity)?;
        let module = self
            .shared
            .as_ref()
            .ok_or_else(|| "ace.desktop.ac-module: no shared module".to_string())?;
        Ok((module, index))
    }

    /// Run the module's init once on every instance.
    pub fn run_init(&mut self) -> Result<(), String> {
        let symbol = self.init.symbol.clone();
        match self.mode {
            StateMode::Module => {
                for index in 0..self.instances.len() {
                    // Safety: init has the `() -> i32` frame the receipt
                    // states and the loader verified the export for.
                    unsafe { call_unit(&self.instances[index], &symbol)? };
                }
            }
            StateMode::Root => {
                let module = self
                    .shared
                    .as_ref()
                    .ok_or_else(|| "ace.desktop.ac-module: no shared module".to_string())?;
                let release = self
                    .state_root
                    .as_ref()
                    .map(|state| state.release_entry.clone());
                for index in 0..self.roots.len() {
                    let status = unsafe {
                        call_root_entry(module, self.roots[index].as_mut_ptr() as i64, &symbol, &[])
                    };
                    if status == 0 {
                        if let Some(slot) = self.stopped.get_mut(index) {
                            *slot = false;
                        }
                        continue;
                    }
                    // PLAN-1165 V-1165-INITFAIL: a failing instance is
                    // released and stopped; the others (and the host) live on.
                    if let Some(release) = release.as_deref() {
                        unsafe {
                            call_root_entry(
                                module,
                                self.roots[index].as_mut_ptr() as i64,
                                release,
                                &[],
                            );
                        }
                    }
                    if let Some(slot) = self.stopped.get_mut(index) {
                        *slot = true;
                    }
                }
            }
        }
        // PLAN-1172: the roots are open — bind the host table before the
        // first handler. A refusal names the service and stops the load.
        self.bind_instances()?;
        Ok(())
    }

    /// PLAN-1172: whether the handler of `msg` takes a payload (its frame
    /// carries more than the state word).
    pub fn handler_takes_payload(&self, msg: &str) -> bool {
        self.handlers
            .iter()
            .find(|handler| handler.msg.as_deref() == Some(msg))
            .is_some_and(|handler| handler.params.len() > 1)
    }

    /// PLAN-1190 (T-04b): whether the handler of `msg` expects a single 64-bit
    /// scalar payload (`f64` / `i64` / `u64`, not a 2-word borrowed `str`).
    pub fn handler_expects_f64(&self, msg: &str) -> bool {
        self.handlers
            .iter()
            .find(|handler| handler.msg.as_deref() == Some(msg))
            .is_some_and(|handler| handler.params.len() == 2 && handler.params[1] == "i64")
    }

    /// PLAN-1172: whether the module calls host services.
    pub fn needs_host(&self) -> bool {
        self.host_receipt.is_some()
    }

    /// PLAN-1172: the services the module's code calls, by symbol.
    pub fn host_services(&self) -> Vec<String> {
        self.host_receipt
            .as_ref()
            .map(|receipt| receipt.services.iter().map(|s| s.symbol.clone()).collect())
            .unwrap_or_default()
    }

    /// PLAN-1172: offer the host's provider. Every service the module's
    /// code touches must be served, with the catalog's signature, under a
    /// capability the host granted — checked here, before any handler.
    pub fn set_host_provider(
        &mut self,
        provider: Box<dyn AcHostProvider>,
        grants: &[String],
    ) -> Result<(), String> {
        let Some(receipt) = self.host_receipt.as_ref() else {
            return Ok(());
        };
        admit_services(&receipt.services, grants, &provider.services())?;
        self.host = Some(HostRuntime::new_for_table_abi(
            &receipt.table_abi,
            provider,
            self.roots.len(),
            host_table_call,
        ));
        Ok(())
    }

    /// PLAN-1172: bind every live instance's root to the host table.
    fn bind_instances(&mut self) -> Result<(), String> {
        let Some(receipt) = self.host_receipt.clone() else {
            return Ok(());
        };
        let Some(mut runtime) = self.host.take() else {
            let services: Vec<&str> = receipt.services.iter().map(|s| s.symbol.as_str()).collect();
            return Err(format!(
                "ace.desktop.ac-module: ac.host.no-provider: the module calls host services ({}) and the host offered none",
                services.join(", ")
            ));
        };
        let outcome = (|| -> Result<(), String> {
            let module = self
                .shared
                .as_ref()
                .ok_or_else(|| "ace.desktop.ac-module: no shared module".to_string())?;
            let entry = module
                .symbol(&receipt.bind_entry)
                .map_err(|error| format!("ace.desktop.ac-module: bind entry: {error}"))?;
            // Safety: the bind export's frame is `(state, table) -> i32`.
            let bind: extern "C" fn(i64, i64) -> i32 =
                unsafe { std::mem::transmute(entry.address()) };
            for index in 0..self.roots.len() {
                if self.stopped.get(index).copied().unwrap_or(false) {
                    runtime.set_bound(index, false);
                    continue;
                }
                let root = self.roots[index].as_mut_ptr() as i64;
                let table = runtime.table() as *const HostTable;
                let status = bind(root, table as i64);
                if status != 0 {
                    let name =
                        ace_native::acmod_host::status_name(status).unwrap_or("ac.host.frame");
                    return Err(format!(
                        "ace.desktop.ac-module: {name}: binding instance i{index} answered {status}"
                    ));
                }
                runtime.set_bound(index, true);
            }
            Ok(())
        })();
        self.host = Some(runtime);
        outcome
    }

    /// PLAN-1172: settle finished host jobs and replay the dispatches that
    /// are ready. A commit reads state and texts back exactly as a direct
    /// dispatch does; a failure is named.
    pub fn poll_host(&mut self) -> (Vec<HostCompletion>, Vec<HostFailure>) {
        let mut completions = Vec::new();
        let mut failures = Vec::new();
        let Some(mut runtime) = self.host.take() else {
            return (completions, failures);
        };
        let ready = runtime.settle();
        for (instance, index) in ready {
            let identity = format!("i{instance}");
            let (msg, args) = match runtime.begin_replay(instance, index) {
                Ok(started) => (started.0.to_string(), started.1.to_vec()),
                Err(error) => {
                    let msg = runtime.dispatch_msg(instance, index).unwrap_or_default();
                    runtime.drop_dispatch(instance, index);
                    failures.push(HostFailure {
                        identity,
                        msg,
                        error,
                    });
                    continue;
                }
            };
            let Some(handler) = self
                .handlers
                .iter()
                .find(|handler| handler.msg.as_deref() == Some(&msg))
            else {
                runtime.drop_dispatch(instance, index);
                continue;
            };
            let Ok(words) = marshal_words(&handler.params, &args) else {
                runtime.drop_dispatch(instance, index);
                continue;
            };
            let module = self.shared.as_ref().expect("root mode maps one module");
            let root = self.roots[instance].as_mut_ptr() as i64;
            let status = unsafe { call_root_entry(module, root, &handler.symbol, &words) };
            match runtime.replayed(status) {
                Replay::Suspended => continue,
                Replay::Refused(code) => {
                    let name = ace_native::acmod_host::status_name(code)
                        .unwrap_or("ac.host.journal-mismatch");
                    failures.push(HostFailure {
                        identity,
                        msg: msg.clone(),
                        error: format!(
                            "ace.desktop.ac-module: {name}: `{msg}` committed without revisiting every call it had issued"
                        ),
                    });
                    continue;
                }
                Replay::Ended => {}
            }
            if status != 0 {
                let name = ace_native::acmod_host::status_name(status)
                    .map(|name| format!(" ({name})"))
                    .unwrap_or_default();
                failures.push(HostFailure {
                    identity,
                    msg: msg.clone(),
                    error: format!(
                        "ace.desktop.ac-module: acmod.call.status: `{msg}` rolled back with status {status}{name}"
                    ),
                });
                continue;
            }
            self.machine_dispatches += 1;
            let states = self.read_all(&identity).unwrap_or_default();
            let texts = self.read_texts(&identity);
            completions.push(HostCompletion {
                identity,
                msg,
                states,
                texts,
            });
        }
        self.host = Some(runtime);
        (completions, failures)
    }

    /// PLAN-1172: the lane is closing. Everything in flight is cancelled —
    /// a closed window's late answers must not write state or publish.
    /// Answers how many dispatches were dropped.
    pub fn cancel_in_flight(&mut self) -> usize {
        self.host
            .as_mut()
            .map(|runtime| runtime.cancel_all())
            .unwrap_or(0)
    }

    /// PLAN-1172: revoke the host services of one instance (`None` =
    /// every instance): in-flight dispatches are dropped and later calls
    /// are refused by name until `grant_host_services` restores them.
    pub fn revoke_host_services(&mut self, instance: Option<&str>) -> Result<usize, String> {
        let index = match instance {
            Some(identity) => Some(self.instance_index(identity)?),
            None => None,
        };
        let Some(runtime) = self.host.as_mut() else {
            return Ok(0);
        };
        Ok(runtime.revoke(index))
    }

    /// PLAN-1172: restore an instance's host services after a revocation.
    pub fn grant_host_services(&mut self, identity: &str) -> Result<(), String> {
        let index = self.instance_index(identity)?;
        if let Some(runtime) = self.host.as_mut() {
            runtime.grant(index);
        }
        Ok(())
    }

    /// PLAN-1172: let `identity` read files below `root` through the host.
    pub fn host_grant_file_read(&mut self, identity: &str, root: &Path) -> Result<(), String> {
        let index = self.instance_index(identity)?;
        match self.host.as_mut() {
            Some(runtime) => runtime.provider_mut().grant_file_read(index, root),
            None => Err("ace.desktop.ac-module: ac.host.no-provider".to_string()),
        }
    }

    /// PLAN-1172: let `identity` also perform `writes` below `root`.
    pub fn host_grant_file_writes(
        &mut self,
        identity: &str,
        root: &Path,
        writes: auto_host_runtime::file_session::FileWritePermissions,
    ) -> Result<(), String> {
        let index = self.instance_index(identity)?;
        match self.host.as_mut() {
            Some(runtime) => runtime
                .provider_mut()
                .grant_file_writes(index, root, writes),
            None => Err("ace.desktop.ac-module: ac.host.no-provider".to_string()),
        }
    }

    /// PLAN-1172: take `identity`'s file root away.
    pub fn host_revoke_file(&mut self, identity: &str) -> Result<(), String> {
        let index = self.instance_index(identity)?;
        if let Some(runtime) = self.host.as_mut() {
            runtime.provider_mut().revoke_file(index);
        }
        Ok(())
    }

    /// PLAN-1173: attach the in-process checked backend session (`auto:back:`)
    /// to the host provider when running a desktop package in merged topology.
    pub fn set_app_backend(&mut self, spec: crate::native_proxy::SessionSpec) -> Result<(), String> {
        if let Some(runtime) = self.host.as_mut() {
            runtime.provider_mut().set_app_backend(spec)?;
        }
        Ok(())
    }

    /// PLAN-146: attach an in-process photo-only backend session when a desktop
    /// package declares `photo_root` without `src/back/api.at`.
    pub fn set_photo_backend(&mut self, app_id: &str) -> Result<(), String> {
        if let Some(runtime) = self.host.as_mut() {
            runtime.provider_mut().set_photo_backend(app_id)?;
        }
        Ok(())
    }

    /// PLAN-1172: in-flight suspended dispatches of one instance.
    pub fn host_in_flight(&self, identity: &str) -> usize {
        let index = self.instance_index(identity).unwrap_or(usize::MAX);
        self.host
            .as_ref()
            .map(|runtime| runtime.in_flight(index))
            .unwrap_or(0)
    }

    /// PLAN-1172: calls the provider really received (side effects issued).
    pub fn host_provider_calls(&self) -> u64 {
        self.host
            .as_ref()
            .map(|runtime| runtime.provider_calls)
            .unwrap_or(0)
    }

    pub fn mount(
        &mut self,
        _identity: &str,
        initials: Vec<(String, InitialValue)>,
    ) -> Result<u64, String> {
        if !initials.is_empty() {
            return Err(
                "ace.desktop.ac-module: the machine module takes no host-supplied initials"
                    .to_string(),
            );
        }
        Ok(1)
    }

    /// Every state cell, read from the instance's own mapped copy (module
    /// mode) or through its field entries (root mode).
    pub fn read_all(&self, identity: &str) -> Option<Vec<(String, AceStateValue)>> {
        if matches!(self.mode, StateMode::Root) {
            let index = self.instance_index(identity).ok()?;
            let module = self.shared.as_ref()?;
            let root = self.roots.get(index)?.as_ptr() as i64;
            let mut states = Vec::with_capacity(self.cells.len());
            for cell in &self.cells {
                states.push((cell.name.clone(), read_root_cell(module, root, cell)?));
            }
            return Some(states);
        }
        let instance = self.instance(identity).ok()?;
        let mut states = Vec::with_capacity(self.cells.len());
        for cell in &self.cells {
            let symbol = instance.symbol(&cell.symbol).ok()?;
            // Safety: the cell is the module's own storage of `cell.width`
            // bytes, mapped and borrowed for `symbol`'s lifetime.
            let value = unsafe {
                let address = symbol.address();
                let word = if cell.width == 4 {
                    u64::from(*(address as *const u32))
                } else {
                    *(address as *const u64)
                };
                scalar_value(cell, word)
            };
            states.push((cell.name.clone(), value));
        }
        Some(states)
    }

    /// Every text leaf, in receipt order, copied out through its thunk.
    pub fn read_texts(&self, identity: &str) -> Option<Vec<String>> {
        if matches!(self.mode, StateMode::Root) {
            let index = self.instance_index(identity).ok()?;
            let module = self.shared.as_ref()?;
            let root = self.roots.get(index)?.as_ptr() as i64;
            let mut texts = Vec::with_capacity(self.texts.len());
            for thunk in &self.texts {
                texts.push(read_root_text(module, root, thunk).ok()?);
            }
            return Some(texts);
        }
        let instance = self.instance(identity).ok()?;
        let mut texts = Vec::with_capacity(self.texts.len());
        for thunk in &self.texts {
            texts.push(read_text(instance, thunk).ok()?);
        }
        Some(texts)
    }

    pub fn dispatch(
        &mut self,
        identity: &str,
        msg: &str,
        args: Option<&[AceStateValue]>,
    ) -> Result<(DispatchOutcome, Option<Vec<String>>), String> {
        let handler = self
            .handlers
            .iter()
            .position(|handler| handler.msg.as_deref() == Some(msg))
            .ok_or_else(|| {
                format!(
                    "ace.desktop.ac-module: acmod.call.rejected: no handler for message `{msg}`"
                )
            })?;
        let symbol = self.handlers[handler].symbol.clone();
        let params = self.handlers[handler].params.clone();
        let record_param = self.handlers[handler].record_param.clone();
        let args = args.unwrap_or(&[]);
        if matches!(self.mode, StateMode::Root) {
            // Marshal the payload words from the receipt frame: `i32` scalars,
            // a `(i64 ptr, i32 len)` pair for a borrowed `Str`, or a lossless
            // binary wire buffer for a `Record` parameter (PLAN-1190).
            let wire_buf = if let Some(schema) = record_param.as_deref() {
                match args {
                    [AceStateValue::Record(fields)] => Some(encode_record_wire(schema, fields)?),
                    _ => {
                        return Err(
                            "ace.desktop.ac-module: acmod.call.rejected: record-param handler expects one Record argument"
                                .to_string(),
                        );
                    }
                }
            } else {
                None
            };
            let words = if let Some(buf) = wire_buf.as_ref() {
                vec![
                    RootWord::I64(buf.as_ptr() as i64),
                    RootWord::I32(buf.len() as i32),
                ]
            } else {
                marshal_words(&params, args)?
            };
            let index = self.instance_index(identity)?;
            if self.stopped.get(index).copied().unwrap_or(false) {
                return Err(format!(
                    "ace.desktop.ac-module: acmod.call.rejected: instance `{identity}` stopped after a failed init"
                ));
            }
            let module = self
                .shared
                .as_ref()
                .ok_or_else(|| "ace.desktop.ac-module: no shared module".to_string())?;
            // PLAN-1172: a module with a host table dispatches through the
            // runtime (its journal), and may answer "suspended".
            let mut runtime = self.host.take();
            // A refusal here leaves the runtime where it was.
            let begun = runtime
                .as_mut()
                .map(|runtime| runtime.begin(index, msg, args));
            if let Some(Err(error)) = begun {
                self.host = runtime;
                return Err(error);
            }
            let root = self.roots[index].as_mut_ptr() as i64;
            let status = unsafe { call_root_entry(module, root, &symbol, &words) };
            let Some(mut runtime) = runtime else {
                if status != 0 {
                    return Err(format!(
                        "ace.desktop.ac-module: acmod.call.status: `{msg}` rolled back with status {status}"
                    ));
                }
                self.finish_dispatch(identity)?;
                return Ok((
                    DispatchOutcome::Delivered(self.read_all(identity).unwrap_or_default()),
                    self.read_texts(identity),
                ));
            };
            let kept = runtime.end(index, status);
            self.host = Some(runtime);
            if status == ace_native::acmod_host::SUSPENDED {
                // A second suspended dispatch gives way, as the AV arm's
                // busy rule: silent, nothing published, no job started.
                if !kept {
                    return Ok((DispatchOutcome::Dropped(DropReason::HttpBusy), None));
                }
                return Ok((DispatchOutcome::InFlight, None));
            }
            if status != 0 {
                let name = ace_native::acmod_host::status_name(status)
                    .map(|name| format!(" ({name})"))
                    .unwrap_or_default();
                return Err(format!(
                    "ace.desktop.ac-module: acmod.call.status: `{msg}` rolled back with status {status}{name}"
                ));
            }
        } else {
            let instance = self.instance(identity)?;
            // Safety: the handler's frame is exactly what the receipt states
            // and the loader admitted (`() -> i32`, or up to three `i32` words).
            unsafe { call_entry(instance, &symbol, &params, args)? };
        }
        self.finish_dispatch(identity)
    }

    /// The tail of a committed dispatch: count it and read the instance.
    fn finish_dispatch(
        &mut self,
        identity: &str,
    ) -> Result<(DispatchOutcome, Option<Vec<String>>), String> {
        self.machine_dispatches += 1;
        let states = self.read_all(identity).ok_or_else(|| {
            format!("ace.desktop.ac-module: state of `{identity}` could not be read back")
        })?;
        let texts = self.read_texts(identity);
        Ok((DispatchOutcome::Delivered(states), texts))
    }
}

/// PLAN-1172: the payload words of one entry call, from the receipt frame.
fn encode_record_wire(
    schema: &[ace_native::acmod_load::RecordParamFieldReceipt],
    fields: &[(String, AceStateValue)],
) -> Result<Vec<u8>, String> {
    use ace_native::acmod_load::RecordParamFieldKindReceipt;
    fn push_scalar(
        out: &mut Vec<u8>,
        type_name: &str,
        width: u32,
        value: &AceStateValue,
    ) -> Result<(), String> {
        match (type_name, width, value) {
            ("bool", 4, AceStateValue::Bool(b)) => out.extend_from_slice(&u32::from(*b).to_le_bytes()),
            ("int", 4, AceStateValue::Int(v)) => out.extend_from_slice(&v.to_le_bytes()),
            ("float", 4, AceStateValue::F32(v)) => out.extend_from_slice(&v.to_bits().to_le_bytes()),
            ("f64", 8, AceStateValue::F64(v)) => out.extend_from_slice(&v.to_bits().to_le_bytes()),
            ("i64", 8, AceStateValue::I64(v)) => out.extend_from_slice(&v.to_le_bytes()),
            ("i64", 8, AceStateValue::Int(v)) => out.extend_from_slice(&i64::from(*v).to_le_bytes()),
            ("u64", 8, AceStateValue::U64(v)) => out.extend_from_slice(&v.to_le_bytes()),
            ("u64", 8, AceStateValue::Int(v)) if *v >= 0 => {
                out.extend_from_slice(&(*v as u64).to_le_bytes())
            }
            _ => {
                return Err(format!(
                    "ace.desktop.ac-module: acmod.call.rejected: cannot encode `{value:?}` as `{type_name}` ({width}B)"
                ))
            }
        }
        Ok(())
    }
    fn push_str(out: &mut Vec<u8>, value: &AceStateValue) -> Result<(), String> {
        match value {
            AceStateValue::Str(s) => {
                let len = i32::try_from(s.len()).map_err(|_| {
                    "ace.desktop.ac-module: acmod.call.rejected: string length exceeds i32"
                        .to_string()
                })?;
                out.extend_from_slice(&len.to_le_bytes());
                out.extend_from_slice(s.as_bytes());
                Ok(())
            }
            other => Err(format!(
                "ace.desktop.ac-module: acmod.call.rejected: expected Str in record wire, got `{other:?}`"
            )),
        }
    }
    let mut out = Vec::new();
    for field in schema {
        let value = fields
            .iter()
            .find(|(name, _)| name == &field.name)
            .map(|(_, v)| v)
            .ok_or_else(|| {
                format!(
                    "ace.desktop.ac-module: acmod.call.rejected: missing record field `{}`",
                    field.name
                )
            })?;
        match &field.kind {
            RecordParamFieldKindReceipt::Scalar { type_name, width } => {
                push_scalar(&mut out, type_name, *width, value)?;
            }
            RecordParamFieldKindReceipt::Str => {
                push_str(&mut out, value)?;
            }
            RecordParamFieldKindReceipt::ListScalar {
                elem_type,
                elem_width,
            } => {
                let AceStateValue::List(items) = value else {
                    return Err(format!(
                        "ace.desktop.ac-module: acmod.call.rejected: field `{}` expects List",
                        field.name
                    ));
                };
                let count = i32::try_from(items.len()).map_err(|_| {
                    "ace.desktop.ac-module: acmod.call.rejected: list length exceeds i32"
                        .to_string()
                })?;
                out.extend_from_slice(&count.to_le_bytes());
                for item in items {
                    push_scalar(&mut out, elem_type, *elem_width, item)?;
                }
            }
            RecordParamFieldKindReceipt::ListStr => {
                let AceStateValue::List(items) = value else {
                    return Err(format!(
                        "ace.desktop.ac-module: acmod.call.rejected: field `{}` expects List",
                        field.name
                    ));
                };
                let count = i32::try_from(items.len()).map_err(|_| {
                    "ace.desktop.ac-module: acmod.call.rejected: list length exceeds i32"
                        .to_string()
                })?;
                out.extend_from_slice(&count.to_le_bytes());
                for item in items {
                    push_str(&mut out, item)?;
                }
            }
            RecordParamFieldKindReceipt::ListRecord { elem_fields } => {
                let AceStateValue::List(items) = value else {
                    return Err(format!(
                        "ace.desktop.ac-module: acmod.call.rejected: field `{}` expects List",
                        field.name
                    ));
                };
                let count = i32::try_from(items.len()).map_err(|_| {
                    "ace.desktop.ac-module: acmod.call.rejected: list length exceeds i32"
                        .to_string()
                })?;
                out.extend_from_slice(&count.to_le_bytes());
                for item in items {
                    let AceStateValue::Record(sub_fields) = item else {
                        return Err(format!(
                            "ace.desktop.ac-module: acmod.call.rejected: field `{}` element expects Record",
                            field.name
                        ));
                    };
                    for lf in elem_fields {
                        let sub_val = sub_fields
                            .iter()
                            .find(|(n, _)| n == &lf.name)
                            .map(|(_, v)| v)
                            .ok_or_else(|| {
                                format!(
                                    "ace.desktop.ac-module: acmod.call.rejected: missing element field `{}`",
                                    lf.name
                                )
                            })?;
                        if lf.is_str {
                            push_str(&mut out, sub_val)?;
                        } else {
                            push_scalar(&mut out, &lf.type_name, lf.width, sub_val)?;
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

fn marshal_words(params: &[String], args: &[AceStateValue]) -> Result<Vec<RootWord>, String> {
    let mut words: Vec<RootWord> = Vec::with_capacity(args.len() + 1);
    let tail = &params[1..];
    let mut arg_index = 0usize;
    let mut param_index = 0usize;
    while param_index < tail.len() {
        let arg = args.get(arg_index).ok_or_else(|| {
            format!(
                "ace.desktop.ac-module: acmod.call.rejected: the handler takes more value(s) than the event carries ({})",
                args.len()
            )
        })?;
        match tail[param_index].as_str() {
            "i32" => {
                words.push(match arg {
                    AceStateValue::Int(value) => RootWord::I32(*value),
                    AceStateValue::Bool(value) => RootWord::I32(i32::from(*value)),
                    other => {
                        return Err(format!(
                            "ace.desktop.ac-module: acmod.call.rejected: a `{other:?}` cannot cross as `i32`"
                        ))
                    }
                });
                param_index += 1;
            }
            "i64" if tail.get(param_index + 1).map(String::as_str) == Some("i32") => {
                match arg {
                    AceStateValue::Str(text) => {
                        words.push(RootWord::I64(text.as_ptr() as i64));
                        words.push(RootWord::I32(text.len() as i32));
                    }
                    other => {
                        return Err(format!(
                            "ace.desktop.ac-module: acmod.call.rejected: a `{other:?}` cannot cross as a borrowed `str`"
                        ))
                    }
                }
                param_index += 2;
            }
            "i64" => {
                words.push(match arg {
                    AceStateValue::F64(value) => RootWord::I64(value.to_bits() as i64),
                    AceStateValue::Int(value) => RootWord::I64(i64::from(*value)),
                    AceStateValue::I64(value) => RootWord::I64(*value),
                    AceStateValue::U64(value) => RootWord::I64(*value as i64),
                    other => {
                        return Err(format!(
                            "ace.desktop.ac-module: acmod.call.rejected: a `{other:?}` cannot cross as `i64`"
                        ))
                    }
                });
                param_index += 1;
            }
            other => {
                return Err(format!(
                    "ace.desktop.ac-module: acmod.call.rejected: parameter carrier `{other}` is not supported by this arm"
                ))
            }
        }
        arg_index += 1;
    }
    if arg_index != args.len() {
        return Err(format!(
            "ace.desktop.ac-module: acmod.call.rejected: the handler takes {} value(s), the event carries {}",
            arg_index,
            args.len()
        ));
    }
    Ok(words)
}

impl Drop for AcGuestEngine {
    fn drop(&mut self) {
        // PLAN-1172: nothing settles after this — a late job has no journal.
        if let Some(mut runtime) = self.host.take() {
            runtime.release();
        }
        if !matches!(self.mode, StateMode::Root) {
            return;
        }
        let Some(module) = self.shared.as_ref() else {
            return;
        };
        let Some(state) = self.state_root.as_ref() else {
            return;
        };
        for root in self.roots.iter_mut() {
            // Safety: the root was allocated from this module's own size and
            // is still owned here; release is idempotent.
            unsafe { call_root_entry(module, root.as_mut_ptr() as i64, &state.release_entry, &[]) };
        }
    }
}

/// Write one per-instance copy of the module bytes under its final name and
/// map it. The copy path is unique per load, so two engines of one source in
/// one process never share a module image.
fn map_copy(
    module_dir: &Path,
    stem: &str,
    instance: usize,
    dll: &Path,
    receipt: &Receipt,
) -> Result<Mapped, String> {
    let copy = module_dir.join(format!(
        "{stem}.i{instance}.{}-{}.acmod.dll",
        std::process::id(),
        COPY_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    // Stage under a name the sweep never matches: another process's sweep
    // must not remove a copy this one has written but not mapped yet.
    let staging = copy.with_extension("dll.staging");
    // Write the bytes rather than `fs::copy`: a copy keeps the source's
    // modification time, and a staging copy dated at the PAIR's build time
    // looks abandoned to every other process.
    std::fs::write(
        &staging,
        std::fs::read(dll)
            .map_err(|e| format!("ace.desktop.ac-module: read {}: {e}", dll.display()))?,
    )
    .map_err(|e| {
        format!(
            "ace.desktop.ac-module: stage {} -> {}: {e}",
            dll.display(),
            staging.display()
        )
    })?;
    let module = acmod_load::LoadedModule::load(&staging, receipt).map_err(|e| {
        let _ = std::fs::remove_file(&staging);
        format!("ace.desktop.ac-module: {}: {e}", staging.display())
    })?;
    // Mapped now, so no sweep can delete it: give it the final name. A
    // rename that fails leaves a mapped copy under the staging name,
    // cleaned up on drop like any other.
    let path = if std::fs::rename(&staging, &copy).is_ok() {
        copy
    } else {
        staging
    };
    Ok(Mapped {
        path,
        module: std::mem::ManuallyDrop::new(module),
    })
}

/// Remove `<stem>.i<n>.<pid>-<seq>.acmod.dll` copies owned by processes
/// other than this one, as far as they can be deleted.
fn sweep_stale_copies(module_dir: &Path, stem: &str) {
    let mine = std::process::id().to_string();
    let Ok(entries) = std::fs::read_dir(module_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(rest) = name
            .strip_prefix(stem)
            .and_then(|rest| rest.strip_prefix(".i"))
        else {
            continue;
        };
        let Some((instance, owner)) = rest.split_once('.') else {
            continue;
        };
        if instance.is_empty() || !instance.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        // Only a finished copy has the pattern. A staging copy
        // (`.acmod.dll.staging`) is either being written and mapped right
        // now by another process — untouchable — or was abandoned by one
        // that died; time tells them apart, the write-to-map window being
        // milliseconds.
        let Some(owner) = owner.strip_suffix(".acmod.dll") else {
            if name.ends_with(".acmod.dll.staging") {
                let own = rest
                    .rsplit_once('.')
                    .and_then(|(_, owner)| owner.strip_suffix(".acmod.dll.staging"))
                    .and_then(|owner| owner.split_once('-'))
                    .is_some_and(|(pid, _)| pid == mine);
                if own {
                    continue;
                }
                if let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) {
                    if modified.elapsed().is_ok_and(|age| age > STAGING_AGE) {
                        // A staging copy that is mapped (its rename failed)
                        // cannot be deleted; that failure is ignored.
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            }
            continue;
        };
        let Some((pid, seq)) = owner.split_once('-') else {
            continue;
        };
        if pid == mine || !pid.bytes().all(|b| b.is_ascii_digit()) || seq.is_empty() {
            continue;
        }
        let _ = std::fs::remove_file(entry.path());
    }
}

fn sha256(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A digest is safe to print in full; anything else is cut to its first
/// eight characters so a misuse cannot echo a whole source.
fn sha256_placeholder(text: &str) -> String {
    if text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(8).collect::<String>())
    }
}

/// A staging copy abandoned by a dead process is at least this old.
const STAGING_AGE: std::time::Duration = std::time::Duration::from_secs(60);

fn parse_receipt_units(value: &serde_json::Value) -> std::collections::BTreeMap<String, String> {
    value["modules"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            Some((
                row["key"].as_str()?.to_string(),
                row["source_sha256"].as_str()?.to_string(),
            ))
        })
        .collect()
}

fn strings(value: Option<&Vec<serde_json::Value>>) -> Vec<String> {
    value
        .into_iter()
        .flatten()
        .filter_map(|item| item.as_str().map(str::to_string))
        .collect()
}

/// Call a `() -> i32` entry of one mapped copy.
///
/// # Safety
///
/// `symbol` must name an export whose frame is `() -> i32`.
unsafe fn call_unit(instance: &Mapped, symbol: &str) -> Result<(), String> {
    call_entry(instance, symbol, &[], &[])
}

/// Call one entry with its scalar payload. `params` is the receipt's frame,
/// `args` the host values; a mismatch is a named refusal, never a cast.
///
/// # Safety
///
/// `symbol` must name an export whose frame is `params -> i32`.
unsafe fn call_entry(
    instance: &Mapped,
    symbol: &str,
    params: &[String],
    args: &[AceStateValue],
) -> Result<(), String> {
    let entry = instance
        .symbol(symbol)
        .map_err(|e| format!("ace.desktop.ac-module: {e}"))?;
    // Safety: the caller guarantees the frame; the export is mapped for
    // `entry`'s borrow.
    let unit: extern "C" fn() -> i32 = std::mem::transmute(entry.address());
    if params.is_empty() {
        if !args.is_empty() {
            return Err(format!(
                "ace.desktop.ac-module: acmod.call.rejected: the handler takes no values, the event carries {}",
                args.len()
            ));
        }
        unit();
        return Ok(());
    }
    if args.len() != params.len() {
        return Err(format!(
            "ace.desktop.ac-module: acmod.call.rejected: the handler takes {} value(s), the event carries {}",
            params.len(),
            args.len()
        ));
    }
    let mut words = Vec::with_capacity(args.len());
    for (param, arg) in params.iter().zip(args) {
        if param != "i32" {
            return Err(format!(
                "ace.desktop.ac-module: acmod.call.rejected: parameter carrier `{param}` is not supported by this arm"
            ));
        }
        let word = match arg {
            AceStateValue::Int(value) => *value,
            AceStateValue::Bool(value) => i32::from(*value),
            other => {
                return Err(format!(
                "ace.desktop.ac-module: acmod.call.rejected: a `{other:?}` cannot cross as `i32`"
            ))
            }
        };
        words.push(word);
    }
    // Safety: the frame is `i32` words -> `i32`, at most three, as admitted.
    match words.as_slice() {
        [a] => {
            std::mem::transmute::<_, extern "C" fn(i32) -> i32>(unit)(*a);
        }
        [a, b] => {
            std::mem::transmute::<_, extern "C" fn(i32, i32) -> i32>(unit)(*a, *b);
        }
        [a, b, c] => {
            std::mem::transmute::<_, extern "C" fn(i32, i32, i32) -> i32>(unit)(*a, *b, *c);
        }
        other => {
            return Err(format!(
                "ace.desktop.ac-module: acmod.call.rejected: {} parameter(s) is outside the arm's frames",
                other.len()
            ))
        }
    }
    Ok(())
}

/// Copy one text leaf's bytes out of the guest through its thunk.
fn read_text(instance: &Mapped, thunk: &str) -> Result<String, String> {
    let symbol = instance
        .symbol(thunk)
        .map_err(|e| format!("ace.desktop.ac-module: {e}"))?;
    // Safety: a text thunk has the `(out: i64, cap: i32) -> i32` frame the
    // builder gave it (`acmod_thunk`).
    unsafe {
        let thunk: extern "C" fn(i64, i32) -> i32 = std::mem::transmute(symbol.address());
        let needed = thunk(0, 0);
        if needed <= i32::MIN / 2 {
            // `i32::MIN + code`: the guest could not produce the text.
            return Err(format!(
                "ace.desktop.ac-module: the guest could not produce a text (code {})",
                needed - i32::MIN
            ));
        }
        if needed == 0 {
            return Ok(String::new());
        }
        if needed > 0 {
            return Err(format!(
                "ace.desktop.ac-module: text thunk reported {needed} without a buffer"
            ));
        }
        let mut bytes = vec![0u8; (-needed) as usize];
        let written = thunk(bytes.as_mut_ptr() as i64, bytes.len() as i32);
        if written < 0 || written as usize > bytes.len() {
            return Err(format!(
                "ace.desktop.ac-module: text thunk wrote {written} of {} bytes",
                bytes.len()
            ));
        }
        bytes.truncate(written as usize);
        String::from_utf8(bytes)
            .map_err(|e| format!("ace.desktop.ac-module: text is not UTF-8: {e}"))
    }
}

/// Call a root-mode entry: the state root leads, then the payload words
/// (`i32`, a wide `i64`, or a borrowed `str` pair). Returns the entry's
/// status word.
///
/// # Safety
///
/// `symbol` must name an export whose frame is `(i64, i32…) -> i32`; `root`
/// must be a buffer of the module's own `state.size` bytes.
/// The payload words a root-mode entry may take after the state root
/// (PLAN-1190, D-1174-02: 16; `St_AddPost` carries five `str` = 10 words).
pub const ROOT_PAYLOAD_WORDS_MAX: usize = 16;

/// One payload word of a root-mode entry frame (`i32` scalar or the `Str`
/// pair's pointer half).
#[derive(Clone, Copy, Debug)]
enum RootWord {
    I32(i32),
    I64(i64),
}

unsafe fn call_root_entry(module: &Mapped, root: i64, symbol: &str, words: &[RootWord]) -> i32 {
    let entry = match module.symbol(symbol) {
        Ok(entry) => entry,
        Err(_) => return i32::MIN,
    };
    use RootWord::{I32 as W32, I64 as W64};
    match words {
        [] => std::mem::transmute::<_, extern "C" fn(i64) -> i32>(entry.address())(root),
        [W32(a)] => {
            std::mem::transmute::<_, extern "C" fn(i64, i32) -> i32>(entry.address())(root, *a)
        }
        [W32(a), W32(b)] => std::mem::transmute::<_, extern "C" fn(i64, i32, i32) -> i32>(
            entry.address(),
        )(root, *a, *b),
        [W32(a), W32(b), W32(c)] => std::mem::transmute::<
            _,
            extern "C" fn(i64, i32, i32, i32) -> i32,
        >(entry.address())(root, *a, *b, *c),
        [W64(a)] => {
            std::mem::transmute::<_, extern "C" fn(i64, i64) -> i32>(entry.address())(root, *a)
        }
        [W64(a), W64(b)] => std::mem::transmute::<_, extern "C" fn(i64, i64, i64) -> i32>(
            entry.address(),
        )(root, *a, *b),
        [W32(a), W64(b)] => std::mem::transmute::<_, extern "C" fn(i64, i32, i64) -> i32>(
            entry.address(),
        )(root, *a, *b),
        // A borrowed `Str` payload: `(i64 ptr, i32 len)`.
        [W64(ptr), W32(len)] => std::mem::transmute::<_, extern "C" fn(i64, i64, i32) -> i32>(
            entry.address(),
        )(root, *ptr, *len),
        [W64(ptr), W32(len), W32(a)] => std::mem::transmute::<
            _,
            extern "C" fn(i64, i64, i32, i32) -> i32,
        >(entry.address())(root, *ptr, *len, *a),
        [W32(a), W64(ptr), W32(len)] => std::mem::transmute::<
            _,
            extern "C" fn(i64, i32, i64, i32) -> i32,
        >(entry.address())(root, *a, *ptr, *len),
        // PLAN-1167 D-1167-07: a longer payload goes out as the uniform word
        // frame. Win64 passes every integer argument in a 64-bit register slot
        // (RCX/RDX/R8/R9) or an 8-byte stack slot, so a `u64` view of each
        // word is exact for both `i32` and `i64`/pointer positions — the
        // callee reads its own declared widths. `ROOT_PAYLOAD_WORDS_MAX` is
        // the frame cap.
        words if words.len() <= ROOT_PAYLOAD_WORDS_MAX => {
            // The widest frame this arm calls; a shorter payload pads with
            // zero words the callee never reads.
            let mut slots = [0u64; ROOT_PAYLOAD_WORDS_MAX];
            for (slot, word) in slots.iter_mut().zip(words) {
                *slot = match word {
                    W32(value) => u64::from(*value as u32),
                    W64(value) => *value as u64,
                };
            }
            let padded = || {
                let mut full = [0u64; 16];
                full[..ROOT_PAYLOAD_WORDS_MAX].copy_from_slice(&slots);
                full
            };
            let full = padded();
            std::mem::transmute::<
                _,
                extern "C" fn(
                    i64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64,
                    u64, u64,
                ) -> i32,
            >(entry.address())(
                root, full[0], full[1], full[2], full[3], full[4], full[5], full[6], full[7],
                full[8], full[9], full[10], full[11], full[12], full[13], full[14], full[15],
            )
        }
        _ => i32::MIN,
    }
}

/// Read one root-mode list cell: the field frame answers the element count,
/// the per-element frame answers each element (scalar word or `str` bytes).
fn read_root_list(
    module: &Mapped,
    root: i64,
    cell: &Cell,
    element: &ListElement,
) -> Option<AceStateValue> {
    let field = module.symbol(&cell.symbol).ok()?;
    // Safety: the field frame is `(state, out, cap, status) -> i32`; a list
    // cell answers the element count as an i32 at `out`.
    let field: extern "C" fn(i64, i64, i32, i64) -> i32 =
        unsafe { std::mem::transmute(field.address()) };
    let mut len: i32 = 0;
    let mut status: i32 = 0;
    let written = field(
        root,
        &mut len as *mut i32 as i64,
        4,
        &mut status as *mut i32 as i64,
    );
    if status != 0 || written != 4 || len < 0 {
        return None;
    }
    let elem = module.symbol(&element.symbol).ok()?;
    // Safety: the element frame is `(state, index, out, cap, status) -> i32`.
    let elem: extern "C" fn(i64, i32, i64, i32, i64) -> i32 =
        unsafe { std::mem::transmute(elem.address()) };
    let mut values = Vec::with_capacity(len as usize);
    for index in 0..len {
        let value = match element.kind {
            ListElemKind::Scalar => {
                let width = element.width as usize;
                let mut word = [0u8; 8];
                let mut status: i32 = 0;
                let written = elem(
                    root,
                    index,
                    word.as_mut_ptr() as i64,
                    width as i32,
                    &mut status as *mut i32 as i64,
                );
                if status != 0 || written as usize != width {
                    return None;
                }
                let bits = u64::from_le_bytes(word);
                match (element.type_name.as_str(), width) {
                    ("bool", _) => AceStateValue::Bool((bits as u32) != 0),
                    ("float", _) => AceStateValue::F32(f32::from_bits(bits as u32)),
                    ("f64", _) => AceStateValue::F64(f64::from_bits(bits)),
                    ("int", _) => AceStateValue::Int(bits as u32 as i32),
                    // i64/u64 have no host value form yet; fail closed rather
                    // than truncate.
                    _ => return None,
                }
            }
            ListElemKind::Str => {
                let mut probe: i32 = 0;
                let mut status: i32 = 0;
                let needed = elem(root, index, 0, 0, &mut status as *mut i32 as i64);
                let _ = &mut probe;
                if status != 0 || needed > 0 {
                    return None;
                }
                let len = if needed == 0 { 0 } else { -needed };
                let mut buf = vec![0u8; len as usize];
                if buf.is_empty() {
                    AceStateValue::Str(String::new())
                } else {
                    let mut status: i32 = 0;
                    let written = elem(
                        root,
                        index,
                        buf.as_mut_ptr() as i64,
                        buf.len() as i32,
                        &mut status as *mut i32 as i64,
                    );
                    if status != 0 || written != len {
                        return None;
                    }
                    AceStateValue::Str(String::from_utf8(buf).ok()?)
                }
            }
            // PLAN-1167 T-02b: the probe answers `-needed`, the fill writes the
            // packed image (scalars at their MIR offsets) followed by each
            // `str` as (u32 LE length, UTF-8 bytes) in declaration order.
            ListElemKind::Record => {
                let mut status: i32 = 0;
                let needed = elem(root, index, 0, 0, &mut status as *mut i32 as i64);
                if status != 0 || needed > 0 {
                    return None;
                }
                let total = if needed == 0 { 0 } else { -needed } as usize;
                let image = element.record_size as usize;
                if total < image {
                    return None;
                }
                let mut buf = vec![0u8; total];
                if total > 0 {
                    let mut status: i32 = 0;
                    let written = elem(
                        root,
                        index,
                        buf.as_mut_ptr() as i64,
                        buf.len() as i32,
                        &mut status as *mut i32 as i64,
                    );
                    if status != 0 || written as usize != total {
                        return None;
                    }
                }
                decode_record_bytes(&buf, image, &element.fields)?
            }
            // PLAN-1175 (V-01): `Dyn` / `Object` list elements answer a JSON
            // UTF-8 representation using the same probe/fill buffer protocol
            // as `Str`; parse into the host's typed `AceStateValue` leaves.
            // A nested list is only a record field kind, never an element.
            ListElemKind::List => return None,
            ListElemKind::Dyn | ListElemKind::Object => {
                let mut status: i32 = 0;
                let needed = elem(root, index, 0, 0, &mut status as *mut i32 as i64);
                if status != 0 || needed > 0 || needed == i32::MIN {
                    return None;
                }
                let len = if needed == 0 { 0 } else { -needed };
                let mut buf = vec![0u8; len as usize];
                if !buf.is_empty() {
                    let mut status: i32 = 0;
                    let written = elem(
                        root,
                        index,
                        buf.as_mut_ptr() as i64,
                        buf.len() as i32,
                        &mut status as *mut i32 as i64,
                    );
                    if status != 0 || written != len {
                        return None;
                    }
                }
                let parsed: serde_json::Value = serde_json::from_slice(&buf).ok()?;
                json_to_ace_state_value(parsed)
            }
        };
        values.push(value);
    }
    Some(AceStateValue::List(values))
}

fn json_to_ace_state_value(value: serde_json::Value) -> AceStateValue {
    match value {
        serde_json::Value::Null => AceStateValue::Str("nil".to_string()),
        serde_json::Value::Bool(b) => AceStateValue::Bool(b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64().and_then(|v| i32::try_from(v).ok()) {
                AceStateValue::Int(i)
            } else {
                AceStateValue::F64(n.as_f64().unwrap_or(0.0))
            }
        }
        serde_json::Value::String(s) => AceStateValue::Str(s),
        serde_json::Value::Array(items) => {
            AceStateValue::List(items.into_iter().map(json_to_ace_state_value).collect())
        }
        serde_json::Value::Object(map) => AceStateValue::Record(
            map.into_iter()
                .map(|(k, v)| (k, json_to_ace_state_value(v)))
                .collect(),
        ),
    }
}

/// Decode a packed record read-back answer (`record_size` raw scalar image
/// followed by trailing `(u32 LE length, bytes)` entries for `Str`/`List`
/// fields in declaration order) into `AceStateValue::Record`.
fn decode_record_bytes(
    buf: &[u8],
    image: usize,
    field_defs: &[ElementField],
) -> Option<AceStateValue> {
    if buf.len() < image {
        return None;
    }
    let mut cursor = image;
    let mut fields = Vec::with_capacity(field_defs.len());
    for field in field_defs {
        let value = match field.kind {
            ListElemKind::Scalar => {
                let at = field.offset as usize;
                let width = field.width as usize;
                if at + width > image || !matches!(width, 4 | 8) {
                    return None;
                }
                let bits = if width == 4 {
                    u32::from_le_bytes(buf[at..at + 4].try_into().ok()?) as u64
                } else {
                    u64::from_le_bytes(buf[at..at + 8].try_into().ok()?)
                };
                match (field.type_name.as_str(), width) {
                    ("bool", _) => AceStateValue::Bool((bits as u32) != 0),
                    ("float" | "f32", _) => AceStateValue::F32(f32::from_bits(bits as u32)),
                    ("f64", _) => AceStateValue::F64(f64::from_bits(bits)),
                    ("int" | "i32", _) => AceStateValue::Int(bits as u32 as i32),
                    ("i64", 8) => AceStateValue::I64(bits as i64),
                    ("u64", 8) => AceStateValue::U64(bits),
                    _ => return None,
                }
            }
            ListElemKind::Str => {
                if cursor + 4 > buf.len() {
                    return None;
                }
                let len = u32::from_le_bytes(buf[cursor..cursor + 4].try_into().ok()?) as usize;
                cursor += 4;
                if cursor + len > buf.len() {
                    return None;
                }
                let text = String::from_utf8(buf[cursor..cursor + len].to_vec()).ok()?;
                cursor += len;
                AceStateValue::Str(text)
            }
            ListElemKind::List => {
                if cursor + 4 > buf.len() {
                    return None;
                }
                let len = u32::from_le_bytes(buf[cursor..cursor + 4].try_into().ok()?) as usize;
                cursor += 4;
                if cursor + len > buf.len() {
                    return None;
                }
                let parsed: serde_json::Value =
                    serde_json::from_slice(&buf[cursor..cursor + len]).ok()?;
                cursor += len;
                json_to_ace_state_value(parsed)
            }
            ListElemKind::Record | ListElemKind::Dyn | ListElemKind::Object => return None,
        };
        fields.push((field.name.clone(), value));
    }
    Some(AceStateValue::Record(fields))
}

/// PLAN-1190: read one record state cell through its serialized record frame.
fn read_root_record(module: &Mapped, root: i64, record: &RecordCell) -> Option<AceStateValue> {
    let symbol = module.symbol(&record.symbol).ok()?;
    let frame: extern "C" fn(i64, i64, i32, i64) -> i32 =
        unsafe { std::mem::transmute(symbol.address()) };
    let mut status: i32 = 0;
    let needed = frame(root, 0, 0, &mut status as *mut i32 as i64);
    if status != 0 || needed > 0 || needed == i32::MIN {
        return None;
    }
    let total = if needed == 0 { 0 } else { -needed } as usize;
    let image = record.record_size as usize;
    if total < image {
        return None;
    }
    let mut buf = vec![0u8; total];
    if total > 0 {
        let mut status: i32 = 0;
        let written = frame(
            root,
            buf.as_mut_ptr() as i64,
            buf.len() as i32,
            &mut status as *mut i32 as i64,
        );
        if status != 0 || written as usize != total {
            return None;
        }
    }
    decode_record_bytes(&buf, image, &record.fields)
}

/// Read one root-mode cell through its field entry.
fn read_root_cell(module: &Mapped, root: i64, cell: &Cell) -> Option<AceStateValue> {
    if let Some(element) = &cell.element {
        return read_root_list(module, root, cell, element);
    }
    if let Some(record) = &cell.record {
        return read_root_record(module, root, record);
    }
    let symbol = module.symbol(&cell.symbol).ok()?;
    // Safety: the field frame is `(state, out, cap, status) -> i32`; `out` is
    // a host buffer of `cap` bytes and `status` a host i32.
    let field: extern "C" fn(i64, i64, i32, i64) -> i32 =
        unsafe { std::mem::transmute(symbol.address()) };
    if cell.width == 16 {
        // A `str` cell answers `-len` when the buffer is short: ask for the
        // length first, then read exactly that many bytes.
        let mut probe_status: i32 = 0;
        let needed = field(root, 0, 0, &mut probe_status as *mut i32 as i64);
        if probe_status != 0 || needed > 0 || needed == i32::MIN {
            return None;
        }
        let len = if needed == 0 { 0 } else { -needed };
        let mut buf = vec![0u8; len as usize];
        if buf.is_empty() {
            return Some(AceStateValue::Str(String::new()));
        }
        let mut status: i32 = 0;
        let written = field(
            root,
            buf.as_mut_ptr() as i64,
            buf.len() as i32,
            &mut status as *mut i32 as i64,
        );
        if status != 0 || written != len {
            return None;
        }
        return String::from_utf8(buf).ok().map(AceStateValue::Str);
    }
    let mut word: i64 = 0;
    let mut status: i32 = 0;
    let written = field(
        root,
        &mut word as *mut i64 as i64,
        8,
        &mut status as *mut i32 as i64,
    );
    if status != 0 || written <= 0 {
        return None;
    }
    Some(scalar_value(cell, word as u64))
}

/// Copy one text leaf's bytes out of a root-mode instance through its thunk
/// (`(state, out, cap) -> i32`).
fn read_root_text(module: &Mapped, root: i64, thunk: &str) -> Result<String, String> {
    let symbol = module
        .symbol(thunk)
        .map_err(|e| format!("ace.desktop.ac-module: {e}"))?;
    // Safety: the stateful thunk frame is what `acmod_thunk` gave it.
    unsafe {
        let thunk: extern "C" fn(i64, i64, i32) -> i32 = std::mem::transmute(symbol.address());
        let needed = thunk(root, 0, 0);
        if needed <= i32::MIN / 2 {
            return Err(format!(
                "ace.desktop.ac-module: the guest could not produce a text (code {})",
                needed - i32::MIN
            ));
        }
        if needed == 0 {
            return Ok(String::new());
        }
        if needed > 0 {
            return Err(format!(
                "ace.desktop.ac-module: text thunk reported {needed} without a buffer"
            ));
        }
        let mut bytes = vec![0u8; (-needed) as usize];
        let written = thunk(root, bytes.as_mut_ptr() as i64, bytes.len() as i32);
        if written < 0 || written as usize > bytes.len() {
            return Err(format!(
                "ace.desktop.ac-module: text thunk wrote {written} of {} bytes",
                bytes.len()
            ));
        }
        bytes.truncate(written as usize);
        String::from_utf8(bytes)
            .map_err(|e| format!("ace.desktop.ac-module: text is not UTF-8: {e}"))
    }
}

/// Derive a filesystem-safe `<stem>` for `<stem>.acmod.*` artifacts by taking
/// the path's file stem and replacing `::` and `:` with `_`.
pub fn sanitize_module_stem(path: &str) -> Result<String, String> {
    let stem = Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or_else(|| format!("ace.desktop.ac-module: `{path}` has no file stem"))?;
    Ok(stem.replace("::", "_").replace(':', "_"))
}

#[cfg(test)]
mod tests {
    use super::sanitize_module_stem;

    #[test]
    fn sanitize_module_stem_handles_package_entry_keys() {
        assert_eq!(sanitize_module_stem("app::app").unwrap(), "app_app");
        assert_eq!(sanitize_module_stem("pkg:mod").unwrap(), "pkg_mod");
        assert_eq!(
            sanitize_module_stem(r"D:\foo\shell.at").unwrap(),
            "shell"
        );
    }
}
