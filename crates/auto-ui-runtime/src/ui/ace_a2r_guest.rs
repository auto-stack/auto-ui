//! PLAN-1074 T-02 (W3): the A2R guest backend of the Node desktop bridge.
//!
//! The AV arm interprets a component program; the AC arm runs the same
//! source as machine code. This arm runs it as **generated Rust**: the
//! shared component front door (`compile_component_event_program_*`) is
//! lowered by `ace-a2x-rust` into a cdylib exporting a stable C surface
//! (`a2r.mod/1`), and the host calls init/seed/handlers, reads cells and
//! copies text leaves through it. Windows, sessions, generations and UI
//! submission stay in `ace_node_desktop` exactly as the other arms.
//!
//! Evidence surface: `guest_dispatches` counts handler calls that really
//! reached the Rust module, and the receipt binds the module bytes to the
//! source SHA-256, so a host that filled state from anywhere else cannot
//! pass as this arm.
//!
//! Checked packages bind HTTP and widget imports before running guest init.

mod widget;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ace_core::source::age_component::compile_component_event_program_allow_stateless;
use ace_core::source::age_h0::LegacyWidgetAlias;
use libloading::Library;
use serde_json::{json, Value};

use super::ace_state_bridge::{AceStateValue, DispatchOutcome};

/// `AUTO_UI_ENGINE=a2r` selects this arm.
pub const ENGINE_A2R: &str = "a2r";
/// Directory holding the source pair `<stem>.a2rmod.{dll,so}` / `.a2rmod.json`.
pub const MODULE_DIR_ENV: &str = "AUTO_UI_A2RMOD_DIR";
/// Optional private writable directory for per-instance loaded copies.
pub const RUNTIME_COPY_DIR_ENV: &str = "AUTO_UI_A2R_RUNTIME_DIR";
/// ABI tag of the generated module.
pub const A2R_MODULE_ABI: &str = "a2r.mod/1";
/// Platform-native cdylib artifact suffix for A2R guest modules.
pub const A2R_MODULE_EXT: &str = if cfg!(windows) {
    "a2rmod.dll"
} else {
    "a2rmod.so"
};

/// File name of the compiled A2R guest shared library for `stem`.
pub fn module_filename(stem: &str) -> String {
    format!("{stem}.{A2R_MODULE_EXT}")
}

fn host_target_tag() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

fn ensure_private_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("a2r.module: create runtime dir {}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let meta = std::fs::symlink_metadata(dir)
            .map_err(|e| format!("a2r.module: stat runtime dir {}: {e}", dir.display()))?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(format!(
                "a2r.module: runtime dir {} must be a real directory",
                dir.display()
            ));
        }
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("a2r.module: chmod runtime dir {}: {e}", dir.display()))?;
    }
    Ok(())
}

/// Resolve the writable private directory used for per-instance loaded copies.
/// On Unix, copies never land in `module_dir` (which may be read-only).
pub fn resolve_runtime_copy_dir(module_dir: &Path) -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os(RUNTIME_COPY_DIR_ENV).filter(|v| !v.is_empty()) {
        let path = PathBuf::from(dir);
        ensure_private_dir(&path)?;
        return Ok(path);
    }
    #[cfg(unix)]
    {
        let base = if let Some(xdg) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty())
        {
            PathBuf::from(xdg).join("autoos-a2r-guest")
        } else {
            std::env::temp_dir().join(format!("autoos-a2r-guest-{}", std::process::id()))
        };
        ensure_private_dir(&base)?;
        Ok(base)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(module_dir)
            .map_err(|e| format!("a2r.module: create {}: {e}", module_dir.display()))?;
        Ok(module_dir.to_path_buf())
    }
}

const CAPABILITIES: [&str; 2] = ["ac.runtime.text.v1", "json.value/1"];

static COPY_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn engine_selected() -> bool {
    std::env::var("AUTO_UI_ENGINE").as_deref() == Ok(ENGINE_A2R)
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Init,
    Seed,
    Handler,
    Text,
}

struct Entry {
    symbol: String,
    msg: Option<String>,
    params: Vec<String>,
    payload: Vec<String>,
}

struct Cell {
    name: String,
    spelling: String,
    width: u32,
    symbol: String,
}

/// One loaded module copy: per-instance copies keep the module's own
/// statics private (the same isolation the AC module lane gets from one
/// mapped image per instance).
struct Copy {
    lib: Option<Library>,
    path: PathBuf,
    symbols: BTreeMap<String, usize>,
}

impl Drop for Copy {
    fn drop(&mut self) {
        // Unload before deleting: Windows refuses to delete a mapped image.
        drop(self.lib.take());
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Copy {
    fn address(&self, symbol: &str) -> Result<usize, String> {
        self.symbols
            .get(symbol)
            .copied()
            .ok_or_else(|| format!("a2r.module.mismatch: `{symbol}` is not exported"))
    }

    fn bind_http(&self, ctx: usize, cb: usize) {
        if let Some(lib) = self.lib.as_ref() {
            if let Ok(bind) =
                unsafe { lib.get::<extern "C" fn(usize, usize) -> i32>(b"a2r.http.bind.v1") }
            {
                let _ = bind(ctx, cb);
            }
        }
    }
}

/// The A2R guest engine: one receipt, one loaded Rust module copy per instance.
pub struct A2rGuestEngine {
    fingerprint: String,
    init: Entry,
    handlers: Vec<Entry>,
    texts: Vec<String>,
    cells: Vec<Cell>,
    instances: Vec<Copy>,
    stopped: Vec<bool>,
    http_provider: Box<std::sync::Mutex<super::ace_state_bridge::UiHttpProvider>>,
    /// Handler calls that reached the Rust module.
    pub guest_dispatches: u64,
}

impl Drop for A2rGuestEngine {
    fn drop(&mut self) {
        for copy in &self.instances {
            copy.bind_http(0, 0);
        }
        self.instances.clear();
    }
}

impl A2rGuestEngine {
    /// Load the source pair from `module_dir`, else `MODULE_DIR_ENV`, else
    /// build it from the source.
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
            Some(dir) => Self::load_from(&dir, path, instances, binding, &sha256(src.as_bytes())),
            None => {
                let dir = super::ace_node_desktop::stable_ui980_root().join("a2rmod");
                build_module(src, path, &dir)?;
                Self::load_from(&dir, path, instances, binding, &sha256(src.as_bytes()))
            }
        }
    }

    /// Load a **package** entry: the entry module plus its `use`d units
    /// (widgets/themes). The receipt binds every unit's SHA-256, so a stale
    /// pair cannot serve a newer package graph.
    pub fn load_package(
        units: &[ace_core::source::packages::PackageModuleInput],
        entry: &str,
        instances: usize,
        module_dir: Option<&Path>,
        binding: SourceBinding,
    ) -> Result<Self, String> {
        let dir = module_dir
            .map(Path::to_path_buf)
            .or_else(|| std::env::var_os(MODULE_DIR_ENV).map(PathBuf::from))
            .unwrap_or_else(|| super::ace_node_desktop::stable_ui980_root().join("a2rmod"));
        let stem = package_stem(units, entry)?;
        let receipt_path = dir.join(format!("{stem}.a2rmod.json"));
        if !receipt_path.is_file() {
            build_package_module(units, entry, &dir)?;
        }
        if binding == SourceBinding::Require {
            verify_package_units(&dir, &stem, units)?;
        }
        let entry_unit = units
            .iter()
            .find(|unit| format!("{}::{}", unit.package, unit.id) == entry)
            .ok_or_else(|| format!("a2r.module: entry `{entry}` is not among the units"))?;
        let source_sha = sha256(entry_unit.source.as_bytes());
        Self::load_from(&dir, &stem, instances, binding, &source_sha)
    }

    /// Load an existing pair, verifying the receipt against the module bytes
    /// and the source.
    pub fn load_from(
        module_dir: &Path,
        path: &str,
        instances: usize,
        binding: SourceBinding,
        source_sha256: &str,
    ) -> Result<Self, String> {
        let stem = sanitize_module_stem(path)?;
        let expected_file = module_filename(&stem);
        let dll = module_dir.join(&expected_file);
        let receipt_path = module_dir.join(format!("{stem}.a2rmod.json"));
        let text = std::fs::read_to_string(&receipt_path)
            .map_err(|e| format!("a2r.module: read {}: {e}", receipt_path.display()))?;
        let receipt: Value = serde_json::from_str(&text)
            .map_err(|e| format!("a2r.module: receipt is not JSON: {e}"))?;
        let abi = receipt["abi"].as_str().unwrap_or("");
        if abi != A2R_MODULE_ABI {
            return Err(format!(
                "a2r.module.mismatch: receipt abi `{abi}` is not `{A2R_MODULE_ABI}`"
            ));
        }
        let receipt_file = receipt["module"]["file"].as_str().unwrap_or("");
        if receipt_file != expected_file {
            return Err(format!(
                "a2r.module.mismatch: receipt module.file `{receipt_file}` does not match `{expected_file}`"
            ));
        }
        if let Some(target) = receipt["module"]["target"].as_str() {
            let expected_target = host_target_tag();
            if target != expected_target {
                return Err(format!(
                    "a2r.module.mismatch: receipt target `{target}` does not match `{expected_target}`"
                ));
            }
        }
        let bytes =
            std::fs::read(&dll).map_err(|e| format!("a2r.module: read {}: {e}", dll.display()))?;
        let declared = receipt["module"]["sha256"].as_str().unwrap_or("");
        if declared.len() != 64 || !declared.eq_ignore_ascii_case(&sha256(&bytes)) {
            return Err(format!(
                "a2r.module.mismatch: the module bytes are not the receipt's module"
            ));
        }
        if binding == SourceBinding::Require {
            let built_from = receipt["source_sha256"].as_str().unwrap_or("");
            if !built_from.eq_ignore_ascii_case(source_sha256) {
                return Err(format!(
                    "a2r.module.mismatch: the module was built from another source (receipt {built_from}, bridge {source_sha256})"
                ));
            }
        }
        let mut init = None;
        let mut seed = None;
        let mut handlers = Vec::with_capacity(8);
        let mut texts = Vec::with_capacity(8);
        for row in receipt["entries"].as_array().into_iter().flatten() {
            let kind = match row["kind"].as_str().unwrap_or("") {
                "init" => Kind::Init,
                "seed" => Kind::Seed,
                "handler" => Kind::Handler,
                "text" => Kind::Text,
                other => {
                    return Err(format!(
                        "a2r.module.mismatch: entry kind `{other}` is unknown"
                    ))
                }
            };
            let entry = Entry {
                symbol: row["symbol"].as_str().unwrap_or_default().to_string(),
                msg: row["msg"].as_str().map(str::to_string),
                params: strings(row["params"].as_array()),
                payload: strings(row["payload"].as_array()),
            };
            if entry.symbol.is_empty() {
                return Err("a2r.module.mismatch: an entry names no symbol".to_string());
            }
            match kind {
                Kind::Init => {
                    if init.replace(entry).is_some() {
                        return Err("a2r.module.mismatch: more than one init entry".to_string());
                    }
                }
                Kind::Seed => {
                    if seed.replace(entry).is_some() {
                        return Err("a2r.module.mismatch: more than one seed entry".to_string());
                    }
                }
                Kind::Handler => handlers.push(entry),
                Kind::Text => texts.push(entry.symbol),
            }
        }
        let init = init.ok_or_else(|| "a2r.module.mismatch: no init entry".to_string())?;
        let mut cells = Vec::with_capacity(8);
        for row in receipt["cells"].as_array().into_iter().flatten() {
            let width = row["width"].as_u64().unwrap_or(0);
            let spelling = row["type"].as_str().unwrap_or_default();
            let str_cell = width == 16 && matches!(spelling, "str" | "Str" | "text");
            if !matches!(width, 1 | 4 | 8) && !str_cell {
                return Err(format!(
                    "a2r.module.mismatch: cell `{}` has width {width}",
                    row["name"].as_str().unwrap_or_default()
                ));
            }
            cells.push(Cell {
                name: row["name"].as_str().unwrap_or_default().to_string(),
                spelling: spelling.to_string(),
                width: width as u32,
                symbol: row["symbol"].as_str().unwrap_or_default().to_string(),
            });
        }
        let copy_dir = resolve_runtime_copy_dir(module_dir)?;
        let mut loaded = Vec::with_capacity(instances);
        for instance in 0..instances {
            loaded.push(load_copy(&copy_dir, &stem, instance, &dll, &receipt)?);
        }
        let http_provider = Box::new(std::sync::Mutex::new(
            super::ace_state_bridge::UiHttpProvider::new(),
        ));
        let http_ctx = (&*http_provider
            as *const std::sync::Mutex<super::ace_state_bridge::UiHttpProvider>)
            as usize;
        for copy in &loaded {
            copy.bind_http(http_ctx, a2r_http_trampoline as usize);
        }
        let mut engine = Self {
            fingerprint: sha256(&bytes),
            init,
            handlers,
            texts,
            cells,
            instances: loaded,
            stopped: vec![false; instances],
            http_provider,
            guest_dispatches: 0,
        };
        engine.run_init()?;
        Ok(engine)
    }

    /// Whether the module answers `msg` (the overlay dispatch gate).
    pub fn has_handler(&self, msg: &str) -> bool {
        self.handlers
            .iter()
            .any(|handler| handler.msg.as_deref() == Some(msg))
    }

    pub fn stopped_instances(&self) -> Vec<usize> {
        self.stopped
            .iter()
            .enumerate()
            .filter_map(|(index, stopped)| stopped.then_some(index))
            .collect()
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn live_identities(&self) -> Vec<String> {
        (0..self.instances.len())
            .filter(|index| !self.stopped.get(*index).copied().unwrap_or(false))
            .map(|index| format!("i{index}"))
            .collect()
    }

    /// A2R modules carry no Tick synthesis rule in this slice.
    pub fn tick_interval_ms(&self) -> Option<u32> {
        None
    }

    fn instance(&self, identity: &str) -> Result<&Copy, String> {
        let index = identity
            .strip_prefix('i')
            .and_then(|rest| rest.parse::<usize>().ok())
            .ok_or_else(|| format!("a2r.module: identity `{identity}`"))?;
        let copy = self
            .instances
            .get(index)
            .ok_or_else(|| format!("a2r.module: identity `{identity}` is beyond the instances"))?;
        if self.stopped.get(index).copied().unwrap_or(false) {
            return Err(format!(
                "a2r.module: instance `{identity}` stopped after a failed init"
            ));
        }
        Ok(copy)
    }

    /// Run the module's init once on every instance.
    pub fn run_init(&mut self) -> Result<(), String> {
        for index in 0..self.instances.len() {
            let status = {
                let symbol = self.init.symbol.clone();
                let copy = &self.instances[index];
                // Safety: init's frame is `() -> i32`, verified at load.
                unsafe {
                    let init: extern "C" fn() -> i32 = std::mem::transmute(copy.address(&symbol)?);
                    init()
                }
            };
            if status != 0 {
                self.stopped[index] = true;
                return Err(format!(
                    "a2r.module: init of instance i{index} failed with status {status}"
                ));
            }
        }
        Ok(())
    }

    pub fn mount(
        &mut self,
        _identity: &str,
        initials: Vec<(String, ace_av::age_component::InitialValue)>,
    ) -> Result<u64, String> {
        if !initials.is_empty() {
            return Err("a2r.module: the Rust module takes no host-supplied initials".to_string());
        }
        Ok(1)
    }

    /// Every state cell, read through its getter.
    pub fn read_all(&self, identity: &str) -> Option<Vec<(String, AceStateValue)>> {
        let copy = self.instance(identity).ok()?;
        let mut states = Vec::with_capacity(self.cells.len());
        for cell in &self.cells {
            if matches!(cell.spelling.as_str(), "str" | "Str" | "text") {
                // A `str` cell is copied out through its byte-copy export.
                let text = read_text(copy, &cell.symbol).ok()?;
                states.push((cell.name.clone(), AceStateValue::Str(text)));
                continue;
            }
            let address = copy.address(&cell.symbol).ok()?;
            // Safety: the getter's frame is `() -> i64`, verified at load.
            let word = unsafe {
                let getter: extern "C" fn() -> i64 = std::mem::transmute(address);
                getter()
            };
            states.push((cell.name.clone(), scalar_value(cell, word)));
        }
        Some(states)
    }

    /// Every text leaf, copied out through its thunk.
    pub fn read_texts(&self, identity: &str) -> Option<Vec<String>> {
        let copy = self.instance(identity).ok()?;
        let mut texts = Vec::with_capacity(self.texts.len());
        for symbol in &self.texts {
            texts.push(read_text(copy, symbol).ok()?);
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
            .ok_or_else(|| format!("a2r.module.call.rejected: no handler for message `{msg}`"))?;
        let symbol = self.handlers[handler].symbol.clone();
        let params = self.handlers[handler].params.clone();
        let payload = &self.handlers[handler].payload;
        let args = args.unwrap_or(&[]);
        let mut words = Vec::with_capacity(params.len());
        let mut arg_index = 0usize;
        let mut param_index = 0usize;
        while param_index < params.len() {
            let arg = args.get(arg_index).ok_or_else(|| {
                format!(
                    "a2r.module.call.rejected: the handler takes more value(s) than the event carries ({})",
                    args.len()
                )
            })?;
            let has_text_carriers =
                params.get(param_index + 1).map(String::as_str) == Some("i32");
            let is_text = payload
                .get(arg_index)
                .map_or(has_text_carriers, |ty| matches!(ty.as_str(), "str" | "Str" | "text"));
            match params[param_index].as_str() {
                "i32" => {
                    words.push(match arg {
                        AceStateValue::Int(value) => Word::I32(*value),
                        AceStateValue::Bool(value) => Word::I32(i32::from(*value)),
                        AceStateValue::F32(value) => Word::I32(value.to_bits() as i32),
                        other => {
                            return Err(format!(
                                "a2r.module.call.rejected: a `{other:?}` cannot cross as `i32`"
                            ))
                        }
                    });
                    param_index += 1;
                }
                "i64" if has_text_carriers && is_text => {
                    match arg {
                        AceStateValue::Str(text) => {
                            words.push(Word::I64(text.as_ptr() as i64));
                            words.push(Word::I32(text.len() as i32));
                        }
                        other => {
                            return Err(format!(
                                "a2r.module.call.rejected: a `{other:?}` cannot cross as a borrowed `str`"
                            ))
                        }
                    }
                    param_index += 2;
                }
                "i64" => {
                    words.push(match arg {
                        AceStateValue::F64(value) => Word::I64(value.to_bits() as i64),
                        AceStateValue::F32(value) => Word::I64(i64::from(value.to_bits())),
                        AceStateValue::Int(value) => Word::I64(i64::from(*value)),
                        AceStateValue::I64(value) => Word::I64(*value),
                        other => {
                            return Err(format!(
                                "a2r.module.call.rejected: a `{other:?}` cannot cross as `i64`"
                            ))
                        }
                    });
                    param_index += 1;
                }
                other => {
                    return Err(format!(
                        "a2r.module.call.rejected: parameter carrier `{other}` is not supported by this arm"
                    ))
                }
            }
            arg_index += 1;
        }
        if arg_index != args.len() {
            return Err(format!(
                "a2r.module.call.rejected: the handler takes {} value(s), the event carries {}",
                arg_index,
                args.len()
            ));
        }
        let address = {
            let copy = self.instance(identity)?.address(&symbol)?;
            copy
        };
        // Safety: the handler's frame is what the receipt states; the
        // loader verified the export.
        let status = unsafe {
            if symbol.ends_with(".frame.v1") {
                let frame: Vec<i64> = words
                    .iter()
                    .map(|word| match word {
                        Word::I32(value) => i64::from(*value),
                        Word::I64(value) => *value,
                    })
                    .collect();
                let call: extern "C" fn(*const i64, usize) -> i32 = std::mem::transmute(address);
                call(frame.as_ptr(), frame.len())
            } else {
                call_words(address, &words)
            }
        };
        if status != 0 {
            return Err(format!(
                "a2r.module.call.status: `{msg}` rolled back with status {status}"
            ));
        }
        self.guest_dispatches += 1;
        let states = self
            .read_all(identity)
            .ok_or_else(|| format!("a2r.module: state of `{identity}` could not be read back"))?;
        let texts = self.read_texts(identity);
        Ok((DispatchOutcome::Delivered(states), texts))
    }

    /// Attach an in-process checked backend session (`auto:back:`) for merged topology.
    pub fn set_app_backend(&mut self, spec: crate::native_proxy::SessionSpec) -> Result<(), String> {
        let session = std::sync::Arc::new(crate::native_proxy::native_files::open_app(&spec)?);
        let mut http = self
            .http_provider
            .lock()
            .map_err(|_| "a2r.host.http: provider lock poisoned".to_string())?;
        http.set_backend(Some(session));
        Ok(())
    }

    /// Attach an in-process photo-only backend session (`photo_root` without `src/back/api.at`).
    pub fn set_photo_backend(&mut self, app_id: &str) -> Result<(), String> {
        let session =
            std::sync::Arc::new(crate::native_proxy::native_files::open_photo_only(app_id)?);
        let mut http = self
            .http_provider
            .lock()
            .map_err(|_| "a2r.host.http: provider lock poisoned".to_string())?;
        http.set_backend(Some(session));
        Ok(())
    }

    /// Host services are not wired in the first slice (named boundary).
    pub fn grant_host_services(&mut self, _identity: &str) -> Result<(), String> {
        Err("a2r.module.host-services: host services are not wired for the A2R arm yet".to_string())
    }

    pub fn host_grant_file_read(&mut self, _identity: &str, _root: &Path) -> Result<(), String> {
        Err("a2r.module.host-services: file reads are not wired for the A2R arm yet".to_string())
    }

    pub fn host_revoke_file(&mut self, _identity: &str) -> Result<(), String> {
        Ok(())
    }

    pub fn poll_host(&mut self) {}
}

unsafe extern "C" fn a2r_http_trampoline(
    ctx: usize,
    sym_ptr: *const u8,
    sym_len: usize,
    url_ptr: *const u8,
    url_len: usize,
    body_ptr: *const u8,
    body_len: usize,
    out_vec: *mut u8,
    write_fn: unsafe extern "C" fn(*mut u8, *const u8, usize),
) -> i32 {
    if ctx == 0 {
        return -1101;
    }
    let sym = if sym_len == 0 {
        ""
    } else if sym_ptr.is_null() {
        return -1108;
    } else {
        match std::str::from_utf8(std::slice::from_raw_parts(sym_ptr, sym_len)) {
            Ok(s) => s,
            Err(_) => return -1108,
        }
    };
    let url = if url_len == 0 {
        ""
    } else if url_ptr.is_null() {
        return -1108;
    } else {
        match std::str::from_utf8(std::slice::from_raw_parts(url_ptr, url_len)) {
            Ok(s) => s,
            Err(_) => return -1108,
        }
    };
    let body = if body_len == 0 {
        ""
    } else if body_ptr.is_null() {
        return -1108;
    } else {
        match std::str::from_utf8(std::slice::from_raw_parts(body_ptr, body_len)) {
            Ok(s) => s,
            Err(_) => return -1108,
        }
    };
    let body_opt = if body.is_empty()
        && matches!(
            sym,
            "auto.http.get.v1" | "auto.http.get-json.v1" | "auto.http.delete.v1"
        ) {
        None
    } else {
        Some(body)
    };
    use ace_av::component_event_sessions::HttpProvider as _;
    let provider = &*(ctx as *const std::sync::Mutex<super::ace_state_bridge::UiHttpProvider>);
    let job = {
        let Ok(mut guard) = provider.lock() else {
            return -1104;
        };
        guard.http_start(sym, url, body_opt)
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        let polled = {
            let Ok(mut guard) = provider.lock() else {
                return -1104;
            };
            guard.http_poll(job)
        };
        if let Some(res) = polled {
            return match res {
                Ok(text) => {
                    write_fn(out_vec, text.as_ptr(), text.len());
                    0
                }
                Err(_) => -1107,
            };
        }
        if std::time::Instant::now() >= deadline {
            return -1105;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

fn strings(value: Option<&Vec<Value>>) -> Vec<String> {
    value
        .into_iter()
        .flatten()
        .filter_map(|item| item.as_str().map(str::to_string))
        .collect()
}

fn scalar_value(cell: &Cell, word: i64) -> AceStateValue {
    match (cell.width, cell.spelling.as_str()) {
        (1, "bool") => AceStateValue::Bool(word != 0),
        (4, "float" | "f32") => AceStateValue::F32(f32::from_bits(word as u32)),
        (4, _) => AceStateValue::Int(word as u32 as i32),
        (8, "i64") => AceStateValue::I64(word),
        _ => AceStateValue::F64(f64::from_bits(word as u64)),
    }
}

#[derive(Clone, Copy, Debug)]
enum Word {
    I32(i32),
    I64(i64),
}

unsafe fn call_words(address: usize, words: &[Word]) -> i32 {
    use Word::{I32 as W32, I64 as W64};
    match words {
        [] => std::mem::transmute::<_, extern "C" fn() -> i32>(address)(),
        [W32(a)] => std::mem::transmute::<_, extern "C" fn(i32) -> i32>(address)(*a),
        [W64(a)] => std::mem::transmute::<_, extern "C" fn(i64) -> i32>(address)(*a),
        [W32(a), W32(b)] => {
            std::mem::transmute::<_, extern "C" fn(i32, i32) -> i32>(address)(*a, *b)
        }
        [W32(a), W64(b)] => {
            std::mem::transmute::<_, extern "C" fn(i32, i64) -> i32>(address)(*a, *b)
        }
        [W64(a), W32(b)] => {
            std::mem::transmute::<_, extern "C" fn(i64, i32) -> i32>(address)(*a, *b)
        }
        [W64(a), W64(b)] => {
            std::mem::transmute::<_, extern "C" fn(i64, i64) -> i32>(address)(*a, *b)
        }
        [W32(a), W32(b), W32(c)] => {
            std::mem::transmute::<_, extern "C" fn(i32, i32, i32) -> i32>(address)(*a, *b, *c)
        }
        [W64(a), W32(b), W32(c)] => {
            std::mem::transmute::<_, extern "C" fn(i64, i32, i32) -> i32>(address)(*a, *b, *c)
        }
        [W32(a), W64(b), W32(c)] => {
            std::mem::transmute::<_, extern "C" fn(i32, i64, i32) -> i32>(address)(*a, *b, *c)
        }
        [W32(a), W32(b), W64(c)] => {
            std::mem::transmute::<_, extern "C" fn(i32, i32, i64) -> i32>(address)(*a, *b, *c)
        }
        [W32(a), W32(b), W32(c), W32(d)] => std::mem::transmute::<
            _,
            extern "C" fn(i32, i32, i32, i32) -> i32,
        >(address)(*a, *b, *c, *d),
        [W32(a), W32(b), W32(c), W32(d), W32(e)] => std::mem::transmute::<
            _,
            extern "C" fn(i32, i32, i32, i32, i32) -> i32,
        >(address)(*a, *b, *c, *d, *e),
        [W32(a), W32(b), W32(c), W32(d), W32(e), W32(f)] => {
            std::mem::transmute::<_, extern "C" fn(i32, i32, i32, i32, i32, i32) -> i32>(address)(
                *a, *b, *c, *d, *e, *f,
            )
        }
        [W64(a), W32(b), W32(c), W32(d)] => std::mem::transmute::<
            _,
            extern "C" fn(i64, i32, i32, i32) -> i32,
        >(address)(*a, *b, *c, *d),
        [W64(a), W32(b), W64(c), W32(d)] => std::mem::transmute::<
            _,
            extern "C" fn(i64, i32, i64, i32) -> i32,
        >(address)(*a, *b, *c, *d),
        [W64(a), W32(b), W64(c), W32(d), W64(e), W32(f)] => {
            std::mem::transmute::<_, extern "C" fn(i64, i32, i64, i32, i64, i32) -> i32>(address)(
                *a, *b, *c, *d, *e, *f,
            )
        }
        _ => i32::MIN,
    }
}

/// Copy one text leaf out through its `(out: *mut u8, cap: i32) -> i32` thunk.
fn read_text(copy: &Copy, symbol: &str) -> Result<String, String> {
    let address = copy.address(symbol)?;
    // Safety: the thunk frame is the one the producer emits.
    unsafe {
        let thunk: extern "C" fn(*mut u8, i32) -> i32 = std::mem::transmute(address);
        let needed = thunk(std::ptr::null_mut(), 0);
        if needed <= i32::MIN / 2 {
            return Err(format!(
                "a2r.module: the guest could not produce a text (code {})",
                needed - i32::MIN
            ));
        }
        if needed == 0 {
            return Ok(String::new());
        }
        if needed > 0 {
            return Err(format!(
                "a2r.module: text thunk reported {needed} without a buffer"
            ));
        }
        let mut bytes = vec![0u8; (-needed) as usize];
        let written = thunk(bytes.as_mut_ptr(), bytes.len() as i32);
        if written < 0 || written as usize > bytes.len() {
            return Err(format!(
                "a2r.module: text thunk wrote {written} of {} bytes",
                bytes.len()
            ));
        }
        bytes.truncate(written as usize);
        String::from_utf8(bytes).map_err(|e| format!("a2r.module: text is not UTF-8: {e}"))
    }
}

fn load_copy(
    copy_dir: &Path,
    stem: &str,
    instance: usize,
    dll: &Path,
    receipt: &Value,
) -> Result<Copy, String> {
    struct FileCleanup(Option<PathBuf>);
    impl Drop for FileCleanup {
        fn drop(&mut self) {
            if let Some(path) = self.0.take() {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    let copy = copy_dir.join(format!(
        "{stem}.i{instance}.{}-{}.{A2R_MODULE_EXT}",
        std::process::id(),
        COPY_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut cleanup = FileCleanup(Some(copy.clone()));
    std::fs::write(&copy, std::fs::read(dll).map_err(|e| e.to_string())?)
        .map_err(|e| format!("a2r.module: write {}: {e}", copy.display()))?;
    // Safety: the bytes are the receipt's module (verified before the copy).
    let lib = unsafe { Library::new(&copy) }
        .map_err(|e| format!("a2r.module: load {}: {e}", copy.display()))?;
    let mut symbols = BTreeMap::new();
    for row in receipt["entries"].as_array().into_iter().flatten() {
        let name = row["symbol"].as_str().unwrap_or_default();
        if let Err(e) = resolve(&lib, name, &mut symbols) {
            drop(lib);
            return Err(e);
        }
        if let Some(thunk) = row["thunk"].as_str() {
            if let Err(e) = resolve(&lib, thunk, &mut symbols) {
                drop(lib);
                return Err(e);
            }
        }
    }
    for row in receipt["cells"].as_array().into_iter().flatten() {
        let name = row["symbol"].as_str().unwrap_or_default();
        if let Err(e) = resolve(&lib, name, &mut symbols) {
            drop(lib);
            return Err(e);
        }
    }
    type WidgetBind = extern "C" fn(ace_a2x_rust::widget_abi::Call);
    if let Ok(bind) = unsafe { lib.get::<WidgetBind>(b"a2r.widget.bind.v1") } {
        bind(widget::call);
    }
    cleanup.0 = None;
    Ok(Copy {
        lib: Some(lib),
        path: copy,
        symbols,
    })
}

fn resolve(lib: &Library, name: &str, symbols: &mut BTreeMap<String, usize>) -> Result<(), String> {
    if name.is_empty() || symbols.contains_key(name) {
        return Ok(());
    }
    let symbol = unsafe { lib.get::<unsafe extern "C" fn()>(name.as_bytes()) }
        .map_err(|e| format!("a2r.module.mismatch: export `{name}`: {e}"))?;
    let address = (*symbol) as usize;
    symbols.insert(name.to_string(), address);
    Ok(())
}

/// Emitted A2R Rust source + metadata (used by `auto gen --render iced`, zero `rustc`).
pub struct EmittedA2rModule {
    pub stem: String,
    pub crate_name: String,
    pub source_sha256: String,
    pub lib_rs: String,
    pub entries_json: Value,
    pub cells_json: Value,
}

/// Emitted A2R Rust package source + metadata (used by checked package emitters without `rustc`).
pub struct EmittedPackageA2rModule {
    pub stem: String,
    pub crate_name: String,
    pub source_sha256: String,
    pub input_hash: String,
    pub lib_rs: String,
    pub entries_json: Value,
    pub cells_json: Value,
    pub unit_map: Vec<(String, String)>,
}

/// Declarative view node projected from ACE component metadata for checked
/// standalone Rust A2R apps (no business logic generated here).
#[derive(Clone, Debug)]
pub enum CheckedViewNode {
    Col {
        style: Option<String>,
        children: Vec<CheckedViewNode>,
    },
    Row {
        style: Option<String>,
        children: Vec<CheckedViewNode>,
    },
    Center {
        style: Option<String>,
        children: Vec<CheckedViewNode>,
    },
    Text {
        leaf_index: usize,
        style: Option<String>,
    },
    Button {
        label: String,
        msg: String,
        style: Option<String>,
    },
}

/// Checked declarative view/shortcut/design plan extracted from an ACE
/// component source for static A2R Linux app emission.
#[derive(Clone, Debug)]
pub struct CheckedViewPlan {
    pub widget_name: String,
    pub root_items: Vec<CheckedViewNode>,
    pub shortcuts: Vec<(String, String)>,
    pub theme_field: Option<String>,
    pub dark_mode_field: Option<String>,
}

fn is_view_event_lambda(item: &ace_core::source::age_component::ComponentViewItem) -> bool {
    matches!(
        item,
        ace_core::source::age_component::ComponentViewItem::Entry(entry)
            if entry.is_event
                && matches!(
                    entry.value,
                    ace_core::source::age_component::ComponentEntryValue::Lambda { foreign: false, .. }
                )
    )
}

fn count_view_event_lambdas(
    items: &[ace_core::source::age_component::ComponentViewItem],
) -> usize {
    use ace_core::source::age_component::ComponentViewItem as V;
    items
        .iter()
        .map(|sub| match sub {
            V::Entry(_) => usize::from(is_view_event_lambda(sub)),
            V::Element(e) => count_view_event_lambdas(&e.items),
            V::For(f) => count_view_event_lambdas(&f.items),
            V::Cond(c) => {
                count_view_event_lambdas(&c.then_items) + count_view_event_lambdas(&c.else_items)
            }
            V::Text(_) => 0,
        })
        .sum()
}

fn entry_style_str(
    items: &[ace_core::source::age_component::ComponentViewItem],
) -> Option<String> {
    use ace_core::source::age_component::{ComponentEntryValue, ComponentViewItem};
    use ace_core::source::ast::ExprKind;
    items.iter().find_map(|sub| match sub {
        ComponentViewItem::Entry(entry) if entry.key == "style" => match &entry.value {
            ComponentEntryValue::Expr(expr) => match &expr.kind {
                ExprKind::StrLit(s) => Some(s.clone()),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    })
}

fn extract_button_spec(
    el: &ace_core::source::age_component::ComponentViewElement,
    lambda_base: usize,
) -> Option<(String, String, Option<String>)> {
    use ace_core::source::age_component::{ComponentEntryValue, ComponentViewItem};
    use ace_core::source::ast::ExprKind;
    let label = el
        .label
        .as_ref()
        .and_then(|e| match &e.kind {
            ExprKind::StrLit(s) => Some(s.clone()),
            _ => None,
        })
        .or_else(|| {
            el.items.iter().find_map(|sub| match sub {
                ComponentViewItem::Text(leaf) => match &leaf.expr.kind {
                    ExprKind::StrLit(s) => Some(s.clone()),
                    _ => None,
                },
                ComponentViewItem::Entry(entry) if entry.key == "text" => match &entry.value {
                    ComponentEntryValue::Expr(expr) => match &expr.kind {
                        ExprKind::StrLit(s) => Some(s.clone()),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            })
        })
        .unwrap_or_default();
    let style = entry_style_str(&el.items);
    let mut msg = None;
    for sub in &el.items {
        if let ComponentViewItem::Entry(entry) = sub {
            if entry.is_event && entry.key.eq_ignore_ascii_case("onclick") {
                if let Some((name, _args)) = entry.message_call() {
                    msg = Some(name.name.clone());
                    break;
                }
                if let ComponentEntryValue::Expr(expr) = &entry.value {
                    if let ExprKind::Field { base, name } = &expr.kind {
                        if matches!(&base.kind, ExprKind::Var(v) if v.name == "self") {
                            msg = Some(name.name.clone());
                            break;
                        }
                    }
                }
            }
        }
    }
    if msg.is_none() {
        if let Some(pos) = el
            .items
            .iter()
            .filter(|sub| is_view_event_lambda(sub))
            .position(|sub| {
                matches!(
                    sub,
                    ComponentViewItem::Entry(entry) if entry.key.eq_ignore_ascii_case("onclick")
                )
            })
        {
            msg = Some(ace_core::source::age_component::view_lambda_message(
                lambda_base + pos,
            ));
        }
    }
    msg.map(|m| (label, m, style))
}

fn collect_checked_view_nodes(
    items: &[ace_core::source::age_component::ComponentViewItem],
    next_leaf: &mut usize,
    lambdas: &mut usize,
) -> Vec<CheckedViewNode> {
    use ace_core::source::age_component::ComponentViewItem;
    let mut out = Vec::new();
    for item in items {
        match item {
            ComponentViewItem::Text(_) => {
                let leaf_index = *next_leaf;
                *next_leaf += 1;
                out.push(CheckedViewNode::Text {
                    leaf_index,
                    style: None,
                });
            }
            ComponentViewItem::Entry(_) => {}
            ComponentViewItem::Cond(c) => {
                out.extend(collect_checked_view_nodes(
                    &c.then_items,
                    next_leaf,
                    lambdas,
                ));
                out.extend(collect_checked_view_nodes(
                    &c.else_items,
                    next_leaf,
                    lambdas,
                ));
            }
            ComponentViewItem::For(f) => {
                out.extend(collect_checked_view_nodes(&f.items, next_leaf, lambdas));
            }
            ComponentViewItem::Element(el) => {
                let lambda_base = *lambdas;
                let direct = el
                    .items
                    .iter()
                    .filter(|sub| is_view_event_lambda(sub))
                    .count();
                *lambdas += direct;
                if matches!(el.tag.as_str(), "text" | "input" | "button" | "checkbox") {
                    *lambdas += count_view_event_lambdas(&el.items).saturating_sub(direct);
                }
                let style = entry_style_str(&el.items);
                match el.tag.as_str() {
                    "text" => {
                        if el.label.is_some() {
                            let leaf_index = *next_leaf;
                            *next_leaf += 1;
                            out.push(CheckedViewNode::Text { leaf_index, style });
                        }
                    }
                    "button" => {
                        if let Some((label, msg, btn_style)) = extract_button_spec(el, lambda_base)
                        {
                            out.push(CheckedViewNode::Button {
                                label,
                                msg,
                                style: btn_style,
                            });
                        }
                    }
                    "row" => {
                        let children = collect_checked_view_nodes(&el.items, next_leaf, lambdas);
                        out.push(CheckedViewNode::Row { style, children });
                    }
                    "center" => {
                        let children = collect_checked_view_nodes(&el.items, next_leaf, lambdas);
                        out.push(CheckedViewNode::Center { style, children });
                    }
                    _ => {
                        let children = collect_checked_view_nodes(&el.items, next_leaf, lambdas);
                        out.push(CheckedViewNode::Col { style, children });
                    }
                }
            }
        }
    }
    out
}

pub(super) fn self_field_name(expr: &ace_core::source::ast::Expr) -> Option<String> {
    use ace_core::source::ast::ExprKind;
    match &expr.kind {
        ExprKind::Field { base, name } if matches!(&base.kind, ExprKind::Var(v) if v.name == "self") => {
            Some(name.name.clone())
        }
        _ => None,
    }
}

/// Extract declarative layout, text leaf mapping, button->message wiring, and
/// `bind` shortcuts from prepared AutoUI component source using the ACE
/// front-end candidate projector. Fails closed if projection fails.
pub fn extract_checked_view_plan(prepared_src: &str) -> Result<CheckedViewPlan, String> {
    let candidates = ace_core::source::age_component::project_component_candidates(prepared_src)
        .map_err(|ds| {
            ds.iter()
                .map(|d| format!("{}: {}", d.code, d.message))
                .collect::<Vec<_>>()
                .join("; ")
        })?;
    let node = candidates
        .first()
        .ok_or_else(|| "a2r.view: no component node candidate found in source".to_string())?;
    let mut next_leaf = 0usize;
    let mut lambdas = 0usize;
    let root_items = collect_checked_view_nodes(&node.view.tree, &mut next_leaf, &mut lambdas);
    let mut shortcuts = super::ace_shortcuts::widget_shortcuts(&node.members, &node.messages)
        .into_iter()
        .collect::<Vec<_>>();
    shortcuts.sort();

    let mut theme_field = None;
    let mut dark_mode_field = None;
    for entry in &node.design {
        if entry.key == "theme" {
            if let Some(expr) = &entry.value {
                theme_field = self_field_name(expr);
            }
        } else if entry.key == "mode" {
            if let Some(cond) = &entry.cond {
                dark_mode_field = self_field_name(cond);
            } else if let Some(expr) = &entry.value {
                dark_mode_field = self_field_name(expr);
            }
        }
    }

    Ok(CheckedViewPlan {
        widget_name: node.name.name.clone(),
        root_items,
        shortcuts,
        theme_field,
        dark_mode_field,
    })
}

/// Derive a filesystem-safe `<stem>` for `<stem>.a2rmod.*` artifacts by taking
/// the path's file stem and replacing `::` and `:` with `_` (matching
/// `load_package`'s `entry.replace("::", "_")` convention).
pub fn sanitize_module_stem(path: &str) -> Result<String, String> {
    let stem = Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or_else(|| format!("a2r.module: `{path}` has no file stem"))?;
    Ok(stem.replace("::", "_").replace(':', "_"))
}

/// `<stem>` for a package entry's `<stem>.a2rmod.*` artifacts: the sanitized
/// entry name plus a short digest of the package graph. Single-file apps all
/// enter as `app::app`, so the entry name alone made every app share one
/// cached module and the unit verification then refused the "foreign" pair
/// instead of serving it (PLAN-1249). With the digest each distinct source
/// set keeps its own pair; `load_package` still re-verifies the receipt.
fn package_stem(
    units: &[ace_core::source::packages::PackageModuleInput],
    entry: &str,
) -> Result<String, String> {
    let mut rows: Vec<(String, String)> = units
        .iter()
        .map(|unit| {
            (
                format!("{}::{}@{}", unit.package, unit.id, unit.version),
                sha256(unit.source.as_bytes()),
            )
        })
        .collect();
    rows.sort();
    let identity = rows
        .iter()
        .map(|(key, source_sha)| format!("{key} {source_sha}\n"))
        .collect::<String>();
    let digest = sha256(identity.as_bytes());
    Ok(format!(
        "{}_pkg_widget1_{}",
        entry.replace("::", "_").replace(':', "_"),
        &digest[..16]
    ))
}

fn sanitize_crate_name(stem: &str) -> String {
    format!("a2r_mod_{stem}")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Emit the A2R Rust module source from a prepared component source without
/// invoking `rustc` (`auto gen --render iced`). Fails before any disk writes.
pub fn emit_module_source(src: &str, path: &str) -> Result<EmittedA2rModule, String> {
    let program = compile_component_event_program_allow_stateless(
        src,
        path,
        LegacyWidgetAlias::Accept,
        &CAPABILITIES
            .iter()
            .map(|c| c.to_string())
            .collect::<Vec<_>>(),
        None,
        true,
    )
    .map_err(|ds| {
        ds.iter()
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    let source_sha = sha256(src.as_bytes());
    let stem = sanitize_module_stem(path)?;
    let module = ace_a2x_rust::assemble_event_program_module(&program, &source_sha, &source_sha)
        .map_err(|e| format!("a2r.module: {e:?}"))?;
    let entries_json = json!(module
        .entries
        .iter()
        .map(|e| json!({
            "ordinal": e.ordinal,
            "symbol": e.symbol,
            "def_id": e.def_id,
            "kind": e.kind.as_str(),
            "msg": e.msg,
            "payload": e.payload,
            "params": e.params,
            "result": e.result,
            "thunk": e.thunk,
        }))
        .collect::<Vec<_>>());
    let cells_json = json!(module
        .cells
        .iter()
        .map(|c| json!({
            "name": c.name,
            "type": c.spelling,
            "width": c.width,
            "symbol": c.symbol,
        }))
        .collect::<Vec<_>>());
    Ok(EmittedA2rModule {
        crate_name: sanitize_crate_name(&stem),
        stem,
        source_sha256: source_sha,
        lib_rs: module.lib_rs,
        entries_json,
        cells_json,
    })
}

fn compile_and_promote_module(
    stem: &str,
    crate_name: &str,
    source_sha: &str,
    input_hash: &str,
    lib_rs: &str,
    entries_json: &Value,
    cells_json: &Value,
    units: Option<&[(String, String)]>,
    module_dir: &Path,
) -> Result<(PathBuf, String), String> {
    std::fs::create_dir_all(module_dir)
        .map_err(|e| format!("a2r.module: create {}: {e}", module_dir.display()))?;
    let stage = module_dir.join(format!(
        ".staging-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&stage)
        .map_err(|e| format!("a2r.module: create staging {}: {e}", stage.display()))?;
    struct StageCleanup(PathBuf);
    impl Drop for StageCleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = StageCleanup(stage.clone());

    let mod_file = module_filename(stem);
    let stage_rs = stage.join(format!("{stem}.a2rmod.rs"));
    std::fs::write(&stage_rs, lib_rs)
        .map_err(|e| format!("a2r.module: write {}: {e}", stage_rs.display()))?;
    let stage_dll = stage.join(&mod_file);
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let output = std::process::Command::new(rustc)
        .args([
            "--edition",
            "2021",
            "--crate-name",
            crate_name,
            "--crate-type",
            "cdylib",
            "-o",
        ])
        .arg(&stage_dll)
        .arg(&stage_rs)
        .current_dir(&stage)
        .output()
        .map_err(|e| format!("a2r.module: spawn rustc: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "a2r.module: rustc failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let bytes = std::fs::read(&stage_dll).map_err(|e| e.to_string())?;
    let module_sha = sha256(&bytes);
    let mut receipt = json!({
        "abi": A2R_MODULE_ABI,
        "module": {
            "file": mod_file,
            "sha256": module_sha,
            "target": host_target_tag(),
            "producer": "ace-a2x-rust",
        },
        "source_sha256": source_sha,
        "input_hash": input_hash,
        "entries": entries_json,
        "cells": cells_json,
    });
    if let Some(units) = units {
        receipt["units"] = json!(units
            .iter()
            .map(|(key, sha)| json!({ "key": key, "sha256": sha }))
            .collect::<Vec<_>>());
    }
    let stage_json = stage.join(format!("{stem}.a2rmod.json"));
    std::fs::write(&stage_json, serde_json::to_string_pretty(&receipt).unwrap())
        .map_err(|e| format!("a2r.module: write {}: {e}", stage_json.display()))?;

    let final_rs = module_dir.join(format!("{stem}.a2rmod.rs"));
    let final_dll = module_dir.join(&mod_file);
    let final_json = module_dir.join(format!("{stem}.a2rmod.json"));
    // Snapshot prior artifacts so a mid-promote error (e.g. locked DLL) rolls
    // back any already-copied files byte-for-byte.
    let prior: Vec<(PathBuf, Option<Vec<u8>>)> = [&final_rs, &final_dll, &final_json]
        .iter()
        .map(|p| ((*p).clone(), std::fs::read(p).ok()))
        .collect();
    for (src_f, dst_f) in [
        (&stage_rs, &final_rs),
        (&stage_dll, &final_dll),
        (&stage_json, &final_json),
    ] {
        if let Err(e) = std::fs::copy(src_f, dst_f) {
            for (orig_path, orig_bytes) in &prior {
                match orig_bytes {
                    Some(b) => {
                        let _ = std::fs::write(orig_path, b);
                    }
                    None => {
                        let _ = std::fs::remove_file(orig_path);
                    }
                }
            }
            return Err(format!("a2r.module: promote {}: {e}", dst_f.display()));
        }
    }
    Ok((final_dll, module_sha))
}

/// Atomically build `<stem>.a2rmod.{rs,dll|so,json}` in `module_dir` (`auto build --render iced`).
/// Compiles in a sibling staging directory and promotes only after `rustc` succeeds,
/// so compile/link errors preserve any previously built artifacts byte-for-byte.
pub fn build_module_atomic(
    src: &str,
    path: &str,
    module_dir: &Path,
) -> Result<(PathBuf, String), String> {
    let emitted = emit_module_source(src, path)?;
    compile_and_promote_module(
        &emitted.stem,
        &emitted.crate_name,
        &emitted.source_sha256,
        &emitted.source_sha256,
        &emitted.lib_rs,
        &emitted.entries_json,
        &emitted.cells_json,
        None,
        module_dir,
    )
}

/// Build the module from a component source into `module_dir`:
/// `<stem>.a2rmod.rs` + `<stem>.a2rmod.dll` + `<stem>.a2rmod.json`.
///
/// This is the explicit build lane: the daily host tests load the published
/// pair instead of invoking a compiler.
pub fn build_module(src: &str, path: &str, module_dir: &Path) -> Result<PathBuf, String> {
    build_module_atomic(src, path, module_dir).map(|(dll, _)| dll)
}

fn verify_package_units(
    dir: &Path,
    stem: &str,
    units: &[ace_core::source::packages::PackageModuleInput],
) -> Result<(), String> {
    let path = dir.join(format!("{stem}.a2rmod.json"));
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("a2r.module: read {}: {e}", path.display()))?;
    let receipt: Value =
        serde_json::from_str(&text).map_err(|e| format!("a2r.module: receipt is not JSON: {e}"))?;
    let rows = receipt["units"].as_array().ok_or_else(|| {
        "a2r.module.mismatch: the receipt does not name its package units".to_string()
    })?;
    let mut declared = BTreeMap::new();
    for row in rows {
        let key = row["key"].as_str().unwrap_or_default();
        let sha = row["sha256"].as_str().unwrap_or_default();
        declared.insert(key.to_string(), sha.to_string());
    }
    for unit in units {
        let key = format!("{}::{}", unit.package, unit.id);
        let expected = sha256(unit.source.as_bytes());
        match declared.get(&key) {
            Some(actual) if actual.eq_ignore_ascii_case(&expected) => {}
            Some(_) => {
                return Err(format!(
                    "a2r.module.mismatch: unit `{key}` was built from another source; rebuild the module"
                ))
            }
            None => {
                return Err(format!(
                    "a2r.module.mismatch: the receipt does not name unit `{key}`"
                ))
            }
        }
    }
    Ok(())
}

/// Emit the checked A2R Rust module source for a package entry without
/// invoking `rustc`. Fails before any disk writes.
pub fn emit_package_module_source(
    units: &[ace_core::source::packages::PackageModuleInput],
    entry: &str,
) -> Result<EmittedPackageA2rModule, String> {
    let mut checked = ace_core::source::age_package::compile_age_package_event_program(
        units,
        entry,
        LegacyWidgetAlias::Accept,
        &PACKAGE_CAPABILITIES
            .iter()
            .map(|c| c.to_string())
            .collect::<Vec<_>>(),
        None,
        true,
    )
    .map_err(|ds| {
        ds.iter()
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    let mut plan = checked
        .checked
        .module_globals()
        .cloned()
        .unwrap_or_default();
    for (index, symbol) in checked.cell_names.iter().enumerate() {
        if !plan.facts.iter().any(|f| &f.symbol == symbol) {
            plan.facts.push(ace_core::verify::GlobalFact {
                symbol: symbol.clone(),
                name: checked
                    .fields
                    .get(index)
                    .map(|f| f.0.clone())
                    .unwrap_or_else(|| symbol.clone()),
                mutable: true,
            });
        }
    }
    checked.checked.set_module_globals(plan);
    let entry_unit = units
        .iter()
        .find(|unit| format!("{}::{}", unit.package, unit.id) == entry)
        .ok_or_else(|| format!("a2r.module: entry `{entry}` is not among the units"))?;
    let source_sha = sha256(entry_unit.source.as_bytes());
    let unit_map: Vec<(String, String)> = units
        .iter()
        .map(|unit| {
            (
                format!("{}::{}", unit.package, unit.id),
                sha256(unit.source.as_bytes()),
            )
        })
        .collect();
    let program = ace_core::source::age_component::ComponentEventProgram {
        checked: checked.checked,
        fields: checked.fields,
        handlers: checked.handlers,
        text_def_ids: checked.text_def_ids,
        scene_values: checked.scene_values,
        batch_values: checked.batch_values,
        init_def_id: "d___age_ev_init".to_string(),
        seed_def_id: "d___age_ev_seed".to_string(),
        cell_names: checked.cell_names,
        text_leaf_count: checked.text_leaf_count,
        list_fields: checked.list_fields,
        absent_handlers: checked.absent_handlers,
        hir_profile: checked.hir_profile,
    };
    let stem = package_stem(units, entry)?;
    let module =
        ace_a2x_rust::assemble_event_program_module(&program, &source_sha, &checked.input_hash)
            .map_err(|e| format!("a2r.module: {e:?}"))?;
    let entries_json = json!(module
        .entries
        .iter()
        .map(|e| json!({
            "ordinal": e.ordinal,
            "symbol": e.symbol,
            "def_id": e.def_id,
            "kind": e.kind.as_str(),
            "msg": e.msg,
            "payload": e.payload,
            "params": e.params,
            "result": e.result,
            "thunk": e.thunk,
        }))
        .collect::<Vec<_>>());
    let cells_json = json!(module
        .cells
        .iter()
        .map(|c| json!({
            "name": c.name,
            "type": c.spelling,
            "width": c.width,
            "symbol": c.symbol,
        }))
        .collect::<Vec<_>>());
    Ok(EmittedPackageA2rModule {
        crate_name: sanitize_crate_name(&stem),
        stem,
        source_sha256: source_sha,
        input_hash: checked.input_hash,
        lib_rs: module.lib_rs,
        entries_json,
        cells_json,
        unit_map,
    })
}

/// Convenience wrapper for external callers that construct package unit specs
/// without depending on `ace_core` directly (`(package, version, id, source)`).
pub fn emit_package_module_source_from_specs(
    units: &[(String, String, String, String)],
    entry: &str,
) -> Result<EmittedPackageA2rModule, String> {
    let converted: Vec<ace_core::source::packages::PackageModuleInput> = units
        .iter()
        .map(|(package, version, id, source)| ace_core::source::packages::PackageModuleInput {
            package: package.clone(),
            version: version.clone(),
            id: id.clone(),
            source: source.clone(),
            provider: None,
        })
        .collect();
    emit_package_module_source(&converted, entry)
}

/// Build the A2R module for a package entry (the original 002 shape: the
/// entry app plus its `use`d widget/theme units).
pub fn build_package_module(
    units: &[ace_core::source::packages::PackageModuleInput],
    entry: &str,
    module_dir: &Path,
) -> Result<PathBuf, String> {
    let emitted = emit_package_module_source(units, entry)?;
    compile_and_promote_module(
        &emitted.stem,
        &emitted.crate_name,
        &emitted.source_sha256,
        &emitted.input_hash,
        &emitted.lib_rs,
        &emitted.entries_json,
        &emitted.cells_json,
        Some(&emitted.unit_map),
        module_dir,
    )
    .map(|(dll, _)| dll)
}

const PACKAGE_CAPABILITIES: [&str; 6] = [
    "ac.runtime.text.v1",
    "http.client/1",
    "json.value/1",
    ace_core::source::widget_host_ops::WIDGET_EDITOR_CAPABILITY,
    ace_core::source::widget_host_ops::WIDGET_HOST_CAPABILITY,
    ace_core::source::packages::PACKAGES_CAPABILITY,
];

/// Source binding policy, mirroring the AC arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceBinding {
    Require,
    Any,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_module_stem_replaces_colons() {
        assert_eq!(sanitize_module_stem("app::app").unwrap(), "app_app");
        assert_eq!(sanitize_module_stem("foo:bar").unwrap(), "foo_bar");
        assert_eq!(sanitize_module_stem("src/app.at").unwrap(), "app");
        assert!(sanitize_module_stem("").is_err());
    }

    #[test]
    fn build_module_atomic_and_load_from_with_double_colon_path() {
        let src = r#"
node C {
    msg { Inc }
    model { var count int = 0 }
    view { text "hi" }
    on { .Inc -> { .count += 1 } }
}
"#;
        let dir = std::env::temp_dir().join(format!(
            "a2r-stem-colon-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let (dll, sha) = build_module_atomic(src, "app::app", &dir)
            .expect("build_module_atomic with app::app path should succeed");
        let expected_dll = module_filename("app_app");
        assert!(
            dll.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == expected_dll),
            "unexpected dll path: {}",
            dll.display()
        );
        assert!(!sha.is_empty());
        let src_sha = sha256(src.as_bytes());
        let mut engine = A2rGuestEngine::load_from(&dir, "app::app", 1, SourceBinding::Require, &src_sha)
            .expect("load_from with app::app path should succeed");
        assert_eq!(engine.read_texts("i0"), Some(vec!["hi".to_string()]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn unit(
        package: &str,
        id: &str,
        source: &str,
    ) -> ace_core::source::packages::PackageModuleInput {
        ace_core::source::packages::PackageModuleInput {
            package: package.into(),
            version: "1.0.0".into(),
            id: id.into(),
            source: source.into(),
            provider: None,
        }
    }

    /// PLAN-1249: every single-file app enters as `app::app`, so the stem
    /// must also carry the package graph — two different sources must not
    /// name the same cached module pair, and the same graph must be stable.
    #[test]
    fn package_stem_separates_same_entry_different_graph() {
        let a = package_stem(&[unit("app", "app", "node A {}")], "app::app").unwrap();
        let b = package_stem(&[unit("app", "app", "node B {}")], "app::app").unwrap();
        let a_again = package_stem(&[unit("app", "app", "node A {}")], "app::app").unwrap();
        assert_ne!(a, b, "different sources shared one module stem");
        assert_eq!(a, a_again, "the same graph must map to a stable stem");
        assert!(a.starts_with("app_app_pkg"), "unexpected stem `{a}`");
        for ch in a.chars() {
            assert!(
                ch.is_ascii_alphanumeric() || ch == '_',
                "stem `{a}` is not a plain file-name token"
            );
        }
    }

    /// PLAN-1249 end to end: two different `app::app` packages load one after
    /// the other out of one module dir (the second used to hit
    /// `a2r.module.mismatch: unit app::app was built from another source`).
    #[test]
    fn load_package_serves_two_same_entry_apps_from_one_dir() {
        let mk = |count: i32| {
            format!(
                "node C {{\n    msg {{ Inc }}\n    model {{ var count int = {count} }}\n    \
                 view {{ text \"v{}\" {{}} }}\n    on {{ .Inc -> {{ .count += 1 }} }}\n}}\n",
                count
            )
        };
        let dir = std::env::temp_dir().join(format!("a2r-pkg-stem-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = A2rGuestEngine::load_package(
            &[unit("app", "app", &mk(1))],
            "app::app",
            1,
            Some(&dir),
            SourceBinding::Require,
        )
        .expect("first app::app package loads");
        assert_eq!(first.read_texts("i0"), Some(vec!["v1".to_string()]));
        let second = A2rGuestEngine::load_package(
            &[unit("app", "app", &mk(2))],
            "app::app",
            1,
            Some(&dir),
            SourceBinding::Require,
        )
        .expect("second app::app package with another source loads from the same dir");
        assert_eq!(second.read_texts("i0"), Some(vec!["v2".to_string()]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A widget page whose `.Inc` handler body is `body`, in the shape the
    /// AutoOS shell modules use (the same single-source lane `desktop.at`
    /// takes through this module).
    fn shell_shaped_page(body: &str) -> String {
        format!(
            "widget Counter {{\n    msg {{ Inc }}\n\n    \
             model {{\n        var a str = \"\"\n        var b str = \"\"\n        var c int = 0\n    }}\n\n    \
             on {{\n        .Inc -> {{\n{body}        }}\n    }}\n\n    \
             view {{\n        text \"x\"\n    }}\n}}\n"
        )
    }

    /// PLAN-1249 (1/2): a `storage.set(..)` statement in an event handler is
    /// a unit-effect statement (a call whose result the source drops). The
    /// A2X view used to refuse it (`a2x.unsupported-stmt: statement kind
    /// Eval is outside the compute surface`), which kept AutoOS
    /// `shell/desktop.at` — every one of whose persistence handlers writes
    /// storage — off the A2R lane. Same entry the tool uses
    /// (`emit_module_source`); the control page (a plain assignment) never
    /// needed the fix.
    #[test]
    fn emit_module_source_admits_a_storage_set_statement_in_a_handler() {
        let page = shell_shaped_page("            storage.set(\"k\", .a)\n");
        emit_module_source(&page, "app.at")
            .map_err(|e| format!("storage.set handler must emit: {e}"))
            .unwrap();
        let control = shell_shaped_page("            .a = \"v\"\n");
        emit_module_source(&control, "app.at").expect("plain assignment handler emits");
    }

    /// PLAN-1249 (2/2): `hay.contains(needle)` in a handler condition is a
    /// checked text-scan call. The record/text lowerer had no arm for it and
    /// reported `a2x.internal: trace intrinsic call carries arguments`; its
    /// runtime had no scan helpers. `desktop.at`'s `.MenuRemove` handler
    /// does exactly this. Control: the same page with `==` instead carries no
    /// scan call, so neither the lowering nor the runtime block is emitted.
    #[test]
    fn emit_module_source_lowers_a_text_find_in_a_handler_condition() {
        let body = |test: &str| {
            format!(
                "            var hay str = \",\" + .a + \",\"\n            \
                 var needle str = \",\" + .b + \",\"\n            if {test} {{\n                \
                 .c = .c + 1\n            }}\n"
            )
        };
        let with_find = emit_module_source(
            &shell_shaped_page(&body("hay.contains(needle) == false")),
            "app.at",
        )
        .map_err(|e| format!("contains condition must emit: {e}"))
        .unwrap();
        assert!(
            with_find.lib_rs.contains("a2x_str_find"),
            "the scan call must be lowered"
        );
        assert!(
            with_find.lib_rs.matches("a2x_str_find").count() >= 2,
            "and its runtime helper appended"
        );
        let control = emit_module_source(&shell_shaped_page(&body("hay == needle")), "app.at")
            .expect("equality control emits");
        assert!(
            !control.lib_rs.contains("a2x_str_find"),
            "a module without a text scan keeps its runtime bytes"
        );
    }

    #[test]
    fn a2r_json_runtime_builds_loads_and_updates_state_cells() {
        let src = r#"
widget JsonProbe {
    msg { Run }
    model {
        var out str = ""
        var count int = 0
        var has_name bool = false
    }
    view { text "json" {} }
    on {
        .Run -> {
            let obj = json.parse("{\"name\":\"AutoOS\",\"n\":42}")
            .has_name = json.has_key(obj, "name")
            .count = json.object_i32("{\"n\":42}", "n", 0)
            .out = json.stringify(obj)
        }
    }
}
"#;
        let dir = std::env::temp_dir().join(format!("a2r-json-runtime-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut engine =
            A2rGuestEngine::load(src, "json_probe.at", 1, None, SourceBinding::Require)
                .expect("JSON widget should build and load on A2R");
        let (outcome, _) = engine
            .dispatch("i0", "Run", None)
            .expect("JSON handler should dispatch");
        match outcome {
            DispatchOutcome::Delivered(states) => {
                let by_name: BTreeMap<String, AceStateValue> = states.into_iter().collect();
                assert_eq!(by_name.get("has_name"), Some(&AceStateValue::Bool(true)));
                assert_eq!(by_name.get("count"), Some(&AceStateValue::Int(42)));
                assert_eq!(
                    by_name.get("out"),
                    Some(&AceStateValue::Str("{\"n\":42,\"name\":\"AutoOS\"}".into()))
                );
            }
            other => panic!("expected Delivered, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "explicit build lane: builds and loads a wide-handler A2R cdylib"]
    fn wide_handler_frame_dispatches_mixed_payload() {
        let src = r#"
node WideHandler {
    msg { Set(str, str, int, str, int) }
    model { var text_value str = "" }
    view { text "wide" {} }
    on {
        .Set(first str, second str, count int, last str, extra int) -> {
            .text_value = first + second + last + (count + extra).str()
        }
    }
}
"#;
        let dir = tempfile::tempdir().unwrap();
        build_module_atomic(src, "wide_handler.at", dir.path()).unwrap();
        let mut engine = A2rGuestEngine::load_from(
            dir.path(),
            "wide_handler.at",
            1,
            SourceBinding::Require,
            &sha256(src.as_bytes()),
        )
        .unwrap();
        let args = [
            AceStateValue::Str("你".into()),
            AceStateValue::Str("好".into()),
            AceStateValue::Int(-7),
            AceStateValue::Str("!".into()),
            AceStateValue::Int(4),
        ];
        assert!(engine.dispatch("i0", "Set", Some(&args[..4])).is_err());
        let (outcome, _) = engine.dispatch("i0", "Set", Some(&args)).unwrap();
        let DispatchOutcome::Delivered(states) = outcome else {
            panic!("wide handler did not deliver");
        };
        assert_eq!(
            states,
            vec![("text_value".into(), AceStateValue::Str("你好!-3".into()))]
        );
    }

    #[test]
    fn a2r_dyn_unpack_list_builds_loads_and_runs() {
        let src = r#"
widget DynListProbe {
    msg { Run }
    model {
        var len int = 0
        var sum int = 0
    }
    view { text "list" {} }
    on {
        .Run -> {
            let rows List = json.parse("[10, 20, 30]")
            .len = rows.len()
            let nums []int = json.parse("[10, 20, 30]")
            var acc int = 0
            for n in nums {
                acc = acc + n
            }
            .sum = acc
        }
    }
}
"#;
        let dir = std::env::temp_dir().join(format!("a2r-dyn-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut engine = A2rGuestEngine::load_package(
            &[unit("app", "app", src)],
            "app::app",
            1,
            Some(&dir),
            SourceBinding::Require,
        )
        .expect("DynListProbe should build and load on A2R");
        let (outcome, _) = engine
            .dispatch("i0", "Run", None)
            .expect("DynListProbe handler should dispatch");
        match outcome {
            DispatchOutcome::Delivered(states) => {
                let by_name: BTreeMap<String, AceStateValue> = states.into_iter().collect();
                assert_eq!(by_name.get("len"), Some(&AceStateValue::Int(3)));
                assert_eq!(by_name.get("sum"), Some(&AceStateValue::Int(60)));
            }
            other => panic!("expected Delivered, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
