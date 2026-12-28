//! Windows x64 host for a build-time pinned ac.mod/1 widget with ac.state/1.
//! Set AUTO_AC_RECEIPT to the absolute receipt path when compiling this host.
//! The receipt and its associated native code are trusted build inputs. No
//! application source, compiler, or VM is needed in the running application.

#[cfg(not(all(windows, target_arch = "x86_64")))]
compile_error!("the AC desktop guest currently targets Windows x64");

use libloading::os::windows::{Library, LOAD_LIBRARY_SEARCH_SYSTEM32};
use serde_json::Value as Json;
use sha2::{Digest, Sha256};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Mutex;

pub const RECEIPT: &str = include_str!(env!("AUTO_AC_RECEIPT"));
type Result<T> = std::result::Result<T, String>;
type RootFn = unsafe extern "system" fn(i64) -> i32;
type FieldFn = unsafe extern "system" fn(i64, i64, i32, i64) -> i32;
type StorageGet = unsafe extern "system" fn(*const u8, i32, *mut u8, i32) -> i32;
type StorageSet = unsafe extern "system" fn(*const u8, i32, *const u8, i32) -> i32;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i32),
    Bool(bool),
    Float(f64),
    Str(String),
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Int,
    Bool,
    F32,
    F64,
    Str,
}

impl Kind {
    fn parse(t: &str) -> Result<Self> {
        match t {
            "int" | "i32" => Ok(Self::Int),
            "bool" => Ok(Self::Bool),
            "float" | "f32" => Ok(Self::F32),
            "f64" | "double" => Ok(Self::F64),
            "Str" | "str" | "text" => Ok(Self::Str),
            _ => Err(format!("unsupported AC scalar {t:?}")),
        }
    }

    fn width(self) -> usize {
        match self {
            Self::Str => 16,
            Self::F64 => 8,
            _ => 4,
        }
    }

    fn params(self) -> &'static [&'static str] {
        match self {
            Self::Str => &["i64", "i32"],
            Self::F64 => &["i64"],
            _ => &["i32"],
        }
    }
}

fn string<'a>(obj: &'a Json, name: &str) -> Result<&'a str> {
    obj[name]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("missing AC {name}"))
}

fn array<'a>(obj: &'a Json, name: &str) -> Result<&'a [Json]> {
    obj[name]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("missing AC {name} array"))
}

fn check_status(operation: &str, status: i32) -> Result<()> {
    if status != 0 {
        return Err(format!("AC {operation} returned status {status}"));
    }
    Ok(())
}

fn byte_len(text: &str) -> Result<i32> {
    i32::try_from(text.len()).map_err(|_| "text exceeds the AC i32 byte limit".to_string())
}

// ac_rt_storage_* and the allocator have shared, unsynchronized module state.
// Windows may return the same mapping for two loads. Reserve that mapping by
// a live export's address, not the spelling of a path. Separate copies can run
// independently. A Guest can move between threads but calls cannot overlap.
static ACTIVE: Mutex<BTreeSet<usize>> = Mutex::new(BTreeSet::new());

#[derive(Debug)]
struct Lease(usize);

impl Lease {
    fn acquire(release: RootFn) -> Result<Self> {
        let key = release as usize;
        if !ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).insert(key) {
            return Err("this AC module is already active".into());
        }
        Ok(Self(key))
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        ACTIVE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.0);
    }
}

fn checked_module(path: &Path, sha256: &str) -> Result<(Library, File)> {
    if !path.is_absolute() {
        return Err("AC module path must be absolute".into());
    }
    // Hold the verified file open without write/delete sharing until unload.
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(path)
        .map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut digest = Sha256::new();
    let mut buf = [0u8; 16384];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("hash AC module: {e}"))?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
    }
    if format!("{:x}", digest.finalize()) != sha256 {
        return Err("AC module SHA-256 does not match the embedded receipt".into());
    }
    // SAFETY: the pinned native module was built with this application. Use
    // an absolute path and restrict its system dependencies to System32.
    let library = unsafe { Library::load_with_flags(path, LOAD_LIBRARY_SEARCH_SYSTEM32) }
        .map_err(|e| format!("load {}: {e}", path.display()))?;
    Ok((library, file))
}

// SAFETY: callers check the export's frame against the pinned ABI. A copied
// function pointer must remain private to the lifetime of its owning library.
unsafe fn symbol<T: Copy>(lib: &Library, name: &str) -> Result<T> {
    unsafe { lib.get::<T>(name.as_bytes()) }
        .map(|entry| *entry)
        .map_err(|e| format!("AC export {name}: {e}"))
}

#[derive(Debug)]
struct Handler {
    symbol: String,
    payload: Vec<Kind>,
}

impl Handler {
    fn parse(library: &Library, row: &Json) -> Result<Self> {
        let symbol = string(row, "symbol")?.to_owned();
        let payload = array(row, "payload")?
            .iter()
            .map(|p| Kind::parse(p.as_str().unwrap_or_default()))
            .collect::<Result<Vec<_>>>()?;
        let mut params = vec!["i64"];
        for p in &payload {
            params.extend_from_slice(p.params());
        }
        if params.len() > 5 || array(row, "params")? != params || array(row, "result")? != ["i32"] {
            return Err(format!("unsupported AC call frame for {symbol}"));
        }
        // Check every declared message up front, including rarely used controls.
        // No function is invoked in this untyped presence check.
        unsafe { library.get::<*const ()>(symbol.as_bytes()) }
            .map_err(|e| format!("AC export {symbol}: {e}"))?;
        Ok(Self { symbol, payload })
    }

    fn call(&self, library: &Library, state: i64, values: &[Value]) -> Result<i32> {
        enum Word {
            Narrow(i32),
            Wide(i64),
        }
        if values.len() != self.payload.len() {
            return Err(format!("wrong payload count for {}", self.symbol));
        }
        let mut words = Vec::new();
        for (kind, value) in self.payload.iter().zip(values) {
            use Word::*;
            match (kind, value) {
                (Kind::Int, Value::Int(i)) => words.push(Narrow(*i)),
                (Kind::Bool, Value::Bool(b)) => words.push(Narrow(i32::from(*b))),
                (Kind::F32, Value::Float(x)) => words.push(Narrow((*x as f32).to_bits() as i32)),
                (Kind::F64, Value::Float(x)) => words.push(Wide(x.to_bits() as i64)),
                (Kind::Str, Value::Str(s)) => {
                    words.push(Wide(s.as_ptr() as i64));
                    words.push(Narrow(byte_len(s)?));
                }
                _ => return Err(format!("wrong AC payload type for {}", self.symbol)),
            }
        }
        // Instantiate the exact Win64 argument types for up to four payload
        // words. A borrowed string occupies two words and lives through call.
        macro_rules! invoke {
            ($rest:expr; [$($ty:ty => $arg:expr,)*]; $($limit:tt)*) => {
                match $rest {
                    [] => {
                        type Call = unsafe extern "system" fn(i64, $($ty,)*) -> i32;
                        // SAFETY: parse checked the frame and the marshalling
                        // above admits only the declared payload types.
                        let call: Call = unsafe { symbol(library, &self.symbol)? };
                        Ok(unsafe { call(state, $($arg,)*) })
                    }
                    _more => invoke!(@more _more; [$($ty => $arg,)*]; $($limit)*),
                }
            };
            (@more $more:ident; $args:tt;) => { Err("AC payload is too large".into()) };
            (@more $more:ident; [$($args:tt)*]; _ $($tail:tt)*) => {
                match $more {
                    [Word::Narrow(x), rest @ ..] => invoke!(rest; [$($args)* i32 => *x,]; $($tail)*),
                    [Word::Wide(x), rest @ ..] => invoke!(rest; [$($args)* i64 => *x,]; $($tail)*),
                    [] => unreachable!(),
                }
            };
        }
        invoke!(words.as_slice(); []; _ _ _ _)
    }
}

pub struct Guest {
    library: Library,
    _file: File,
    _lease: Lease,
    storage_declared: bool,
    storage: OnceCell<Result<(StorageGet, StorageSet)>>,
    root: Box<[u64]>,
    handlers: BTreeMap<String, Handler>,
    fields: BTreeMap<String, (Kind, FieldFn)>,
    release_fn: Option<RootFn>,
}

impl std::fmt::Debug for Guest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Guest")
            .field("fields", &self.fields.len())
            .field("handlers", &self.handlers.len())
            .finish_non_exhaustive()
    }
}

impl Guest {
    pub fn load_embedded() -> Result<Self> {
        Self::load(RECEIPT)
    }

    pub fn load(receipt: &str) -> Result<Self> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Self::load_path(receipt, &exe.with_file_name("app.acmod.dll"))
    }

    /// Initialize the native root only. A host may restore the application's
    /// storage before dispatching its first user-defined message (e.g. Init).
    pub fn load_path(receipt: &str, absolute_dll: &Path) -> Result<Self> {
        if receipt != RECEIPT {
            return Err("AC receipt differs from this build".into());
        }
        let r: Json = serde_json::from_str(receipt).map_err(|e| format!("AC receipt: {e}"))?;
        let state = &r["state"];
        if r["abi"] != "ac.mod/1"
            || r["module"]["state_mode"] != "root"
            || state["abi"] != "ac.state/1"
            || state["align"] != 8
            || state["size_entry"] != "acmod.state.size.v1"
            || state["open_entry"] != "acmod.state.open.v1"
            || state["release_entry"] != "acmod.state.release.v1"
        {
            return Err("unsupported AC module/state ABI".into());
        }
        let (library, file) = checked_module(absolute_dll, string(&r["module"], "sha256")?)?;
        // SAFETY: ac.state/1 fixes these two signatures. The root is allocated
        // with the required alignment after comparing both size declarations.
        let release: RootFn = unsafe { symbol(&library, "acmod.state.release.v1")? };
        let lease = Lease::acquire(release)?;
        let size_fn: unsafe extern "system" fn() -> i32 =
            unsafe { symbol(&library, "acmod.state.size.v1")? };
        let size = unsafe { size_fn() };
        if size <= 0 || state["size"] != size {
            return Err("AC state size mismatch".into());
        }
        let mut fields = BTreeMap::new();
        for row in array(&r, "cells")? {
            let name = string(row, "name")?;
            let kind = Kind::parse(string(row, "type")?)?;
            if row["width"] != kind.width() {
                return Err(format!("invalid AC field width for {name}"));
            }
            // SAFETY: all supported ac.state/1 fields use the same copy-out ABI.
            let read: FieldFn = unsafe { symbol(&library, string(row, "field_entry")?)? };
            if fields.insert(name.to_owned(), (kind, read)).is_some() {
                return Err(format!("duplicate AC field {name}"));
            }
        }
        let mut handlers = BTreeMap::new();
        let mut init = None;
        for row in array(&r, "entries")? {
            match row["kind"].as_str() {
                Some("init") => {
                    let entry = Handler::parse(&library, row)?;
                    if !entry.payload.is_empty() || init.replace(entry).is_some() {
                        return Err("invalid AC initializer".into());
                    }
                }
                Some("handler") => {
                    let name = string(row, "msg")?;
                    let entry = Handler::parse(&library, row)?;
                    if handlers.insert(name.to_owned(), entry).is_some() {
                        return Err(format!("duplicate AC handler {name}"));
                    }
                }
                _ => {}
            }
        }
        let init = init.ok_or("missing AC initializer")?;
        let mut guest = Self {
            library,
            _file: file,
            _lease: lease,
            storage_declared: r["storage_exports"].as_array().is_some_and(|exports| {
                ["ac_rt_storage_get", "ac_rt_storage_set"]
                    .iter()
                    .all(|name| exports.iter().any(|item| item == name))
            }),
            storage: OnceCell::new(),
            root: vec![0; (size as usize).div_ceil(8)].into_boxed_slice(),
            handlers,
            fields,
            release_fn: Some(release),
        };
        let root = guest.root.as_mut_ptr() as i64;
        check_status("init", init.call(&guest.library, root, &[])?)?;
        Ok(guest)
    }

    pub fn dispatch(&mut self, name: &str, payload: &[Value]) -> Result<()> {
        let handler = self
            .handlers
            .get(name)
            .ok_or_else(|| format!("unknown AC message {name}"))?;
        let status = handler.call(&self.library, self.root.as_mut_ptr() as i64, payload)?;
        check_status(name, status)
    }

    pub fn read(&self, name: &str) -> Result<Value> {
        let &(kind, field) = self
            .fields
            .get(name)
            .ok_or_else(|| format!("unknown AC field {name}"))?;
        let copy = |out: *mut u8, cap: i32| {
            let mut status = 0i32;
            // SAFETY: root, output and status are live for this synchronous
            // read. The field function never stores the borrowed addresses.
            let n = unsafe {
                field(
                    self.root.as_ptr() as i64,
                    out as i64,
                    cap,
                    (&mut status as *mut i32) as i64,
                )
            };
            check_status(name, status)?;
            Ok(n)
        };
        if matches!(kind, Kind::Str) {
            return copy_text(copy).map(Value::Str);
        }
        let mut word = 0u64;
        let n = copy((&mut word as *mut u64).cast(), 8)?;
        if n != kind.width() as i32 {
            return Err(format!("AC field {name} returned {n} bytes"));
        }
        Ok(match kind {
            Kind::Int => Value::Int(word as i32),
            Kind::Bool => Value::Bool(word != 0),
            Kind::F32 => Value::Float(f32::from_bits(word as u32) as f64),
            Kind::F64 => Value::Float(f64::from_bits(word)),
            Kind::Str => unreachable!(),
        })
    }

    pub fn read_all(&self) -> Result<BTreeMap<String, Value>> {
        self.fields
            .keys()
            .map(|name| Ok((name.clone(), self.read(name)?)))
            .collect()
    }

    fn storage_exports(&self) -> Result<(StorageGet, StorageSet)> {
        self.storage
            .get_or_init(|| {
                if !self.storage_declared {
                    return Err("AC receipt does not declare the storage exports".into());
                }
                // SAFETY: these names fix the get/set signatures in the linked
                // runtime. Cache only after the receipt and both exports agree.
                unsafe {
                    Ok((
                        symbol(&self.library, "ac_rt_storage_get")?,
                        symbol(&self.library, "ac_rt_storage_set")?,
                    ))
                }
            })
            .clone()
    }

    /// These optional exports use the linked AC runtime's per-image table.
    /// Missing keys and saved empty values both read as the empty string.
    pub fn storage_get(&self, key: &str) -> Result<String> {
        let key_len = byte_len(key)?;
        // SAFETY: this name fixes the ac_rt_storage_get ABI. The borrowed key
        // and destination remain live until the runtime returns.
        let (get, _) = self.storage_exports()?;
        copy_text(|out, cap| Ok(unsafe { get(key.as_ptr(), key_len, out, cap) }))
    }

    pub fn storage_set(&mut self, key: &str, value: &str) -> Result<()> {
        let (k, v) = (byte_len(key)?, byte_len(value)?);
        // SAFETY: ac_rt_storage_set copies both buffers synchronously.
        let (_, set) = self.storage_exports()?;
        check_status("storage_set", unsafe {
            set(key.as_ptr(), k, value.as_ptr(), v)
        })
    }

    fn close(&mut self) -> Result<()> {
        if let Some(release) = self.release_fn.take() {
            // SAFETY: the module remains mapped; this is the same root passed
            // to init. release is defined even after a failed initializer.
            check_status("release", unsafe { release(self.root.as_mut_ptr() as i64) })?;
        }
        Ok(())
    }

    pub fn release(mut self) -> Result<()> {
        self.close()
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

fn copy_text(copy: impl Fn(*mut u8, i32) -> Result<i32>) -> Result<String> {
    let probe = copy(std::ptr::null_mut(), 0)?;
    if probe == 0 {
        return Ok(String::new());
    }
    // Runtime errors are also negative. Cap allocation, then require the
    // second read to return exactly the probed size (never a status code).
    let len = probe
        .checked_neg()
        .filter(|n| (1..=64 * 1024 * 1024).contains(n))
        .ok_or_else(|| format!("invalid AC text length/status {probe}"))?;
    let mut bytes = vec![0; len as usize];
    let written = copy(bytes.as_mut_ptr(), len)?;
    if written != len {
        return Err(format!("AC text copy returned {written}, expected {len}"));
    }
    String::from_utf8(bytes).map_err(|e| format!("AC text is not UTF-8: {e}"))
}
