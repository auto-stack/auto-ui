//! The Windows AC tile-map guest. The renderer consumes the exact files
//! admitted by the package's machine-code resource initializer.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::age_resources::{CAP_AGE2D_TILEMAP, TILE_MAP_LOAD_SYMBOL};
use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};
use ace_native::acmod::{self, AcmodEntryKind, AcmodProduct};
use ace_native::acmod_host::{self as host, HostArg, HostFrame, HostTable};
use ace_native::acmod_load::{self, LoadedModule, Receipt};
use agp::render2d::tilemap::MapError;
use agp::render2d::tilemap_gpu::TileMapFiles;

fn error(detail: impl Into<String>) -> MapError {
    MapError::new("tilemap.ac", detail)
}

pub struct AcTileMapModule {
    pub(super) sources: Vec<(String, String)>,
    pub(super) entry: String,
    product: AcmodProduct,
    receipt: Receipt,
    loaded: LoadedModule,
    tick: Option<CandidateEntry>,
    output_root: PathBuf,
    text_runtime: PathBuf,
    // The revision directory can be removed after the library is unmapped.
    _revision: Option<RevisionOutput>,
}

struct RevisionOutput {
    path: PathBuf,
    files: Option<(PathBuf, PathBuf)>,
}

impl RevisionOutput {
    fn new(parent: &Path) -> Result<Self, MapError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = parent.join(format!(
                "revision-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, files: None }),
                Err(failure) if failure.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(failure) => return Err(error(failure.to_string())),
            }
        }
    }
}

impl Drop for RevisionOutput {
    fn drop(&mut self) {
        if let Some((module, receipt)) = &self.files {
            let _ = std::fs::remove_file(module);
            let _ = std::fs::remove_file(receipt);
        }
        let _ = std::fs::remove_dir(&self.path);
    }
}

impl AcTileMapModule {
    /// Prepare once before starting the scene. Each mount gets its own root.
    pub fn build(
        sources: Vec<(String, String)>,
        entry: &str,
        output: &Path,
    ) -> Result<Rc<Self>, MapError> {
        if !cfg!(target_arch = "x86_64") {
            return Err(error("the AC tile-map player requires Windows x64"));
        }
        let text = std::env::var_os("ACE_TEXT_RUNTIME_LIB")
            .map(PathBuf::from)
            .ok_or_else(|| error("ACE_TEXT_RUNTIME_LIB must name a prepared text runtime"))?;
        let text = text
            .canonicalize()
            .map_err(|failure| error(failure.to_string()))?;
        std::fs::create_dir_all(output).map_err(|failure| error(failure.to_string()))?;
        let output = output
            .canonicalize()
            .map_err(|failure| error(failure.to_string()))?;
        Self::build_revision(sources, entry, output, text, None)
    }

    fn build_revision(
        sources: Vec<(String, String)>,
        entry: &str,
        output_root: PathBuf,
        text_runtime: PathBuf,
        mut revision: Option<RevisionOutput>,
    ) -> Result<Rc<Self>, MapError> {
        let output = revision
            .as_ref()
            .map_or(&output_root, |revision| &revision.path);
        let inputs: Vec<_> = sources
            .iter()
            .map(|(id, source)| PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: id.clone(),
                source: source.clone(),
                provider: None,
            })
            .collect();
        let capabilities =
            [PACKAGES_CAPABILITY, "ac.runtime.text.v1", CAP_AGE2D_TILEMAP].map(str::to_owned);
        let product = acmod::build_root_package(
            &inputs,
            &format!("app::{entry}"),
            LegacyWidgetAlias::Reject,
            &capabilities,
            output,
            std::slice::from_ref(&text_runtime),
        )
        .map_err(|failure| error(failure.to_string()))?;
        if let Some(revision) = &mut revision {
            revision.files = Some((product.module_path.clone(), product.receipt_path.clone()));
        }
        let receipt = acmod_load::parse_receipt(&product.receipt_json)
            .map_err(|failure| error(failure.to_string()))?;
        let binding = receipt
            .host
            .as_ref()
            .ok_or_else(|| error("missing asset table"))?;
        if !binding.bind_before_init()
            || binding.services.len() != 1
            || binding.services[0].symbol != TILE_MAP_LOAD_SYMBOL
        {
            return Err(error("unexpected AC tile-map host services"));
        }
        let loaded = LoadedModule::load(&product.module_path, &receipt)
            .map_err(|failure| error(failure.to_string()))?;
        let tick = product
            .entries
            .iter()
            .find(|entry| entry.msg.as_deref() == Some("Life.Tick"))
            .map(|entry| {
                if entry.kind != AcmodEntryKind::Handler || entry.params != ["i64"] {
                    return Err(error("unsupported AC Life.Tick frame"));
                }
                let symbol = receipt.candidate_symbols[entry.ordinal as usize]
                    .as_deref()
                    .ok_or_else(|| error("missing AC Life.Tick candidate entry"))?;
                let export = loaded
                    .symbol(symbol)
                    .map_err(|failure| error(failure.to_string()))?;
                // The receipt binds a root-only handler with two candidate words.
                Ok(unsafe { std::mem::transmute(export.address()) })
            })
            .transpose()?;
        Ok(Rc::new(Self {
            sources,
            entry: entry.into(),
            product,
            receipt,
            loaded,
            tick,
            output_root,
            text_runtime,
            _revision: revision,
        }))
    }

    fn address(&self, symbol: &str) -> Result<*const (), MapError> {
        let export = self
            .loaded
            .symbol(symbol)
            .map_err(|failure| error(failure.to_string()))?;
        // The loaded module is retained by every guest that uses an export.
        Ok(unsafe { export.address() })
    }

    fn camera(&self, root: i64, name: &str) -> Result<i32, String> {
        let cell = self
            .product
            .cells
            .iter()
            .find(|cell| {
                cell.name == name
                    && cell.width == 4
                    && matches!(cell.spelling.as_str(), "int" | "i32")
            })
            .ok_or_else(|| format!("missing AC integer camera field {name:?}"))?;
        let address = self
            .address(&cell.symbol)
            .map_err(|failure| failure.to_string())?;
        // Root field readers borrow the instance and write to caller storage.
        let read: extern "C" fn(i64, i64, i32, i64) -> i32 =
            unsafe { std::mem::transmute(address) };
        let mut value = 0i32;
        let mut status = 0i32;
        let len = read(
            root,
            (&mut value as *mut i32) as i64,
            4,
            (&mut status as *mut i32) as i64,
        );
        if len != 4 || status != 0 {
            return Err(format!(
                "AC camera {name:?} returned {len} bytes, status {status}"
            ));
        }
        Ok(value)
    }
}

struct AssetHost {
    root: PathBuf,
    admitted: BTreeMap<String, Arc<TileMapFiles>>,
    digest: [u8; host::ASSET_DIGEST_BYTES as usize],
    failure: Option<MapError>,
}

impl AssetHost {
    fn load(&mut self, path: &str) -> Result<HostArg, MapError> {
        let files = match self.admitted.get(path) {
            Some(files) => Arc::clone(files),
            None => {
                let files = Arc::new(TileMapFiles::load(&self.root, path)?);
                self.admitted.insert(path.into(), Arc::clone(&files));
                files
            }
        };
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for (&byte, digits) in files
            .asset
            .sha256()
            .iter()
            .zip(self.digest.chunks_exact_mut(2))
        {
            digits[0] = HEX[usize::from(byte >> 4)];
            digits[1] = HEX[usize::from(byte & 15)];
        }
        let length = i32::try_from(files.asset.byte_length())
            .map_err(|_| error("asset length exceeds the AC identity carrier"))?;
        Ok(HostArg {
            kind: host::ASSET_IDENTITY_RESULT,
            a: self.digest.as_ptr() as u64,
            b: length as u64,
        })
    }
}

unsafe extern "system" fn asset_call(
    context: i64,
    service: u32,
    _sequence: u32,
    frame: *mut HostFrame,
) -> i32 {
    if frame.is_null() || context == 0 || host::service_id(TILE_MAP_LOAD_SYMBOL) != Some(service) {
        return host::ST_FRAME;
    }
    // Only this module's synchronous call can reach the pinned host.
    let (frame, context) = unsafe { (&mut *frame, &*(context as *const RefCell<AssetHost>)) };
    let Ok(mut context) = context.try_borrow_mut() else {
        return host::ST_REENTRY;
    };
    let argument = frame.args[0];
    if frame.argc != 1 || argument.kind != 1 || argument.a == 0 || argument.b > 64 * 1024 {
        return host::ST_FRAME;
    }
    // The checked guest lends its pathname for the duration of the call.
    let bytes = unsafe { std::slice::from_raw_parts(argument.a as *const u8, argument.b as usize) };
    let Ok(path) = std::str::from_utf8(bytes) else {
        return host::ST_FRAME;
    };
    match context.load(path) {
        Ok(result) => {
            frame.out = result;
            0
        }
        Err(failure) => {
            context.failure = Some(failure);
            host::ST_HOST_FAILURE
        }
    }
}

type RootEntry = extern "C" fn(i64) -> i32;
type CandidateEntry = extern "C" fn(i64, i64, i64) -> i32;

pub(super) struct CandidateState<'a> {
    module: &'a AcTileMapModule,
    root: i64,
}

impl CandidateState<'_> {
    pub(super) fn camera(&self, name: &str) -> Result<i32, String> {
        self.module.camera(self.root, name)
    }
}

struct CandidateCall<'a, F, T> {
    module: &'a AcTileMapModule,
    check: Option<F>,
    result: Option<Result<T, MapError>>,
}

unsafe extern "system" fn check_candidate<F, T>(context: i64, root: i64) -> i32
where
    F: FnOnce(CandidateState<'_>) -> Result<T, MapError>,
{
    // The checked entry calls back synchronously while this context is live.
    let call = unsafe { &mut *(context as *mut CandidateCall<'_, F, T>) };
    let Some(check) = call.check.take() else {
        return host::ST_FRAME;
    };
    let result = catch_unwind(AssertUnwindSafe(|| {
        check(CandidateState {
            module: call.module,
            root,
        })
    }))
    .unwrap_or_else(|_| Err(error("tile-map candidate validation panicked")));
    let status = if result.is_ok() { 0 } else { host::ST_DENIED };
    call.result = Some(result);
    status
}

pub(super) struct AcTileMapGuest {
    module: Rc<AcTileMapModule>,
    root: Vec<u64>,
    host: Box<RefCell<AssetHost>>,
    table: Box<HostTable>,
    release: RootEntry,
}

impl AcTileMapGuest {
    pub(super) fn open(module: Rc<AcTileMapModule>, asset_root: &Path) -> Result<Self, MapError> {
        let state = module
            .receipt
            .state
            .as_ref()
            .ok_or_else(|| error("missing AC state root"))?;
        let binding = module
            .receipt
            .host
            .as_ref()
            .ok_or_else(|| error("missing AC binding"))?;
        let init = module
            .product
            .entries
            .iter()
            .find(|entry| entry.kind == AcmodEntryKind::Init && entry.params == ["i64"])
            .ok_or_else(|| error("missing AC init entry"))?;
        if state.align as usize > std::mem::align_of::<u64>() {
            return Err(error("AC root alignment exceeds the host carrier"));
        }
        // These export frames are declared by the checked builder and receipt.
        let (open, release, bind, initialize): (
            RootEntry,
            RootEntry,
            extern "C" fn(i64, i64) -> i32,
            RootEntry,
        ) = unsafe {
            (
                std::mem::transmute(module.address(&state.open_entry)?),
                std::mem::transmute(module.address(&state.release_entry)?),
                std::mem::transmute(module.address(&binding.bind_entry)?),
                std::mem::transmute(module.address(&init.symbol)?),
            )
        };
        let mut root = vec![0u64; (state.size as usize).div_ceil(8)];
        let host = Box::new(RefCell::new(AssetHost {
            root: asset_root.to_owned(),
            admitted: BTreeMap::new(),
            digest: [0; host::ASSET_DIGEST_BYTES as usize],
            failure: None,
        }));
        let table = Box::new(HostTable::with_assets(
            (&*host as *const RefCell<AssetHost>) as i64,
            asset_call,
        ));
        Self::check(open(root.as_mut_ptr() as i64))?;
        let mut guest = Self {
            module,
            root,
            host,
            table,
            release,
        };
        let root = guest.root.as_mut_ptr() as i64;
        Self::check(bind(root, (&*guest.table as *const HostTable) as i64))?;
        let status = initialize(root);
        if let Some(failure) = guest.host.borrow_mut().failure.take() {
            return Err(failure);
        }
        Self::check(status)?;
        Ok(guest)
    }

    fn check(status: i32) -> Result<(), MapError> {
        if status == 0 {
            Ok(())
        } else {
            Err(error(format!(
                "{} ({status})",
                host::status_name(status).unwrap_or("ac.state.failure")
            )))
        }
    }

    pub(super) fn camera(&self, name: &str) -> Result<i32, String> {
        self.module.camera(self.root.as_ptr() as i64, name)
    }

    pub(super) fn replace_module(
        &self,
        id: &str,
        source: &str,
    ) -> Result<Rc<AcTileMapModule>, MapError> {
        let module = &self.module;
        let mut sources = module.sources.clone();
        let (_, text) = sources
            .iter_mut()
            .find(|(name, _)| name == id)
            .ok_or_else(|| MapError::new("source.session.module-unknown", id))?;
        *text = source.to_owned();
        let revision = RevisionOutput::new(&module.output_root)?;
        AcTileMapModule::build_revision(
            sources,
            &module.entry,
            module.output_root.clone(),
            module.text_runtime.clone(),
            Some(revision),
        )
    }

    pub(super) fn tick<T, F>(&mut self, check: F) -> Result<T, MapError>
    where
        F: FnOnce(CandidateState<'_>) -> Result<T, MapError>,
    {
        let root = self.root.as_mut_ptr() as i64;
        let Some(tick) = self.module.tick else {
            return check(CandidateState {
                module: &self.module,
                root,
            });
        };
        let mut call = CandidateCall {
            module: &self.module,
            check: Some(check),
            result: None,
        };
        let status = tick(
            root,
            (&mut call as *mut CandidateCall<'_, F, T>) as i64,
            check_candidate::<F, T> as *const () as i64,
        );
        if let Some(failure) = self.host.borrow_mut().failure.take() {
            return Err(failure);
        }
        match call.result {
            Some(Err(failure)) => Err(failure),
            result => {
                Self::check(status)?;
                result.ok_or_else(|| error("AC Life.Tick did not validate the candidate"))?
            }
        }
    }

    pub(super) fn files(&self, path: &str) -> Result<Arc<TileMapFiles>, MapError> {
        self.host
            .borrow()
            .admitted
            .get(path)
            .cloned()
            .ok_or_else(|| error(format!("AC package did not admit {path:?}")))
    }
}

impl Drop for AcTileMapGuest {
    fn drop(&mut self) {
        (self.release)(self.root.as_mut_ptr() as i64);
    }
}
