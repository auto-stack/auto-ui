//! The Windows AC graphics asset guest. The renderer consumes the exact files
//! admitted by the package's machine-code resource initializer.

use std::cell::RefCell;
use std::collections::{btree_map::Entry, BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::age_package::AgePackageDescription;
use ace_core::source::age_resources::{
    CAP_AGE2D_TILEMAP, CAP_AGE3D_SCENE_ASSET, SCENE_ASSET_LOAD_SYMBOL, TILE_MAP_LOAD_SYMBOL,
};
use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};
use ace_native::acmod::{self, AcmodEntryKind, AcmodProduct};
use ace_native::acmod_host::{self as host, HostArg, HostFrame, HostTable};
use ace_native::acmod_load::{self, LoadedModule, Receipt};
use agp::render2d::tilemap::MapError;
use agp::render2d::tilemap_gpu::TileMapFiles;

use crate::authoring::assets::{MAX_ASSETS, MAX_GEOMETRY, MAX_RAW_TOTAL};
use crate::authoring::gfx_host_arms::NeutralGfxHost;
use crate::authoring::scene_assets::SceneAsset;

fn error(detail: impl Into<String>) -> MapError {
    MapError::new("age.ac.asset", detail)
}

#[derive(Clone, Copy)]
pub(crate) enum AssetProfile {
    Map,
    Scene,
}

impl AssetProfile {
    fn capability(self) -> &'static str {
        match self {
            Self::Map => CAP_AGE2D_TILEMAP,
            Self::Scene => CAP_AGE3D_SCENE_ASSET,
        }
    }

    fn resource_symbol(self) -> &'static str {
        match self {
            Self::Map => TILE_MAP_LOAD_SYMBOL,
            Self::Scene => SCENE_ASSET_LOAD_SYMBOL,
        }
    }
}

pub struct AcAssetModule {
    pub(crate) sources: Vec<(String, String)>,
    pub(crate) entry: String,
    profile: AssetProfile,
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

impl AcAssetModule {
    /// Prepare once before starting the scene. Each mount gets its own root.
    pub fn build(
        sources: Vec<(String, String)>,
        entry: &str,
        output: &Path,
    ) -> Result<Rc<Self>, MapError> {
        Self::build_with_profile(sources, entry, output, AssetProfile::Map)
    }

    pub(crate) fn build_with_profile(
        sources: Vec<(String, String)>,
        entry: &str,
        output: &Path,
        profile: AssetProfile,
    ) -> Result<Rc<Self>, MapError> {
        if !cfg!(target_arch = "x86_64") {
            return Err(error("the AC asset player requires Windows x64"));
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
        Self::build_revision(sources, entry, output, text, profile, None)
    }

    fn build_revision(
        sources: Vec<(String, String)>,
        entry: &str,
        output_root: PathBuf,
        text_runtime: PathBuf,
        profile: AssetProfile,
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
        let capabilities = [
            PACKAGES_CAPABILITY,
            "ac.runtime.text.v1",
            profile.capability(),
        ]
        .map(str::to_owned);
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
        if let Some(binding) = &receipt.host {
            if !binding.bind_before_init()
                || binding.services.len() != 1
                || binding.services[0].symbol != profile.resource_symbol()
            {
                return Err(error("unexpected AC asset host services"));
            }
        }
        let loaded = LoadedModule::load(&product.module_path, &receipt)
            .map_err(|failure| error(failure.to_string()))?;
        let tick = product
            .entries
            .iter()
            .find(|entry| {
                matches!(profile, AssetProfile::Map) && entry.msg.as_deref() == Some("Life.Tick")
            })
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
            profile,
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
    profile: AssetProfile,
    admitted: BTreeMap<String, ImportedAsset>,
    origins: BTreeMap<String, String>,
    scene_identities: BTreeSet<String>,
    retained: [usize; 3],
    digest: [u8; host::ASSET_DIGEST_BYTES as usize],
    failure: Option<MapError>,
}

enum ImportedAsset {
    Map(Arc<TileMapFiles>),
    Scene(Arc<SceneAsset>),
}

impl AssetHost {
    fn load(&mut self, path: &str) -> Result<HostArg, MapError> {
        let count = self.admitted.len();
        let files = match self.admitted.entry(path.to_owned()) {
            Entry::Occupied(asset) => asset.into_mut(),
            Entry::Vacant(asset) => {
                let files = match self.profile {
                    AssetProfile::Map => {
                        ImportedAsset::Map(Arc::new(TileMapFiles::load(&self.root, path)?))
                    }
                    AssetProfile::Scene => {
                        if count >= MAX_ASSETS {
                            return Err(error("resource limit: mounted scene asset count"));
                        }
                        let host = NeutralGfxHost::new(Vec::new(), &self.root);
                        let imported = host.scene_asset(path).map_err(error)?;
                        let digest = &imported.identity.closure_sha256;
                        if !self.scene_identities.contains(digest) {
                            let retained = [0, 1, 2].map(|index| {
                                self.retained[index].saturating_add(imported.retained_bytes[index])
                            });
                            if retained[0] > MAX_RAW_TOTAL
                                || retained[1] > MAX_GEOMETRY
                                || retained[2] > MAX_GEOMETRY
                            {
                                return Err(error("resource limit: mounted scene closure union"));
                            }
                            self.scene_identities.insert(digest.clone());
                            self.retained = retained;
                        }
                        ImportedAsset::Scene(Arc::new(imported))
                    }
                };
                asset.insert(files)
            }
        };
        let bytes = match files {
            ImportedAsset::Map(files) => {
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
                files.asset.byte_length()
            }
            ImportedAsset::Scene(files) => {
                self.digest
                    .copy_from_slice(files.identity.closure_sha256.as_bytes());
                files.identity.byte_length
            }
        };
        let length = i32::try_from(bytes)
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
    if frame.is_null() || context == 0 {
        return host::ST_FRAME;
    }
    // Only this module's synchronous call can reach the pinned host.
    let (frame, context) = unsafe { (&mut *frame, &*(context as *const RefCell<AssetHost>)) };
    let Ok(mut context) = context.try_borrow_mut() else {
        return host::ST_REENTRY;
    };
    if host::service_id(context.profile.resource_symbol()) != Some(service) {
        return host::ST_FRAME;
    }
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
            let failure = if let Some(origin) = context.origins.get(path) {
                MapError::new(failure.code, format!("{origin}: {}", failure.detail))
            } else {
                failure
            };
            context.failure = Some(failure);
            host::ST_HOST_FAILURE
        }
    }
}

type RootEntry = extern "C" fn(i64) -> i32;
type BindEntry = extern "C" fn(i64, i64) -> i32;
type CandidateEntry = extern "C" fn(i64, i64, i64) -> i32;

pub(crate) struct CandidateState<'a> {
    module: &'a AcAssetModule,
    root: i64,
}

impl CandidateState<'_> {
    pub(crate) fn camera(&self, name: &str) -> Result<i32, String> {
        self.module.camera(self.root, name)
    }
}

struct CandidateCall<'a, F, T> {
    module: &'a AcAssetModule,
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

pub(crate) struct AcAssetGuest {
    module: Rc<AcAssetModule>,
    root: Vec<u64>,
    host: Box<RefCell<AssetHost>>,
    table: Box<HostTable>,
    release: RootEntry,
}

impl AcAssetGuest {
    pub(crate) fn open(
        module: Rc<AcAssetModule>,
        asset_root: &Path,
        description: &AgePackageDescription,
    ) -> Result<Self, MapError> {
        let state = module
            .receipt
            .state
            .as_ref()
            .ok_or_else(|| error("missing AC state root"))?;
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
        let (open, release, initialize): (RootEntry, RootEntry, RootEntry) = unsafe {
            (
                std::mem::transmute(module.address(&state.open_entry)?),
                std::mem::transmute(module.address(&state.release_entry)?),
                std::mem::transmute(module.address(&init.symbol)?),
            )
        };
        let bind: Option<BindEntry> = module
            .receipt
            .host
            .as_ref()
            .map(|binding| {
                let address = module.address(&binding.bind_entry)?;
                // A verified host binding declares the `(root, table)` frame.
                Ok::<BindEntry, MapError>(unsafe { std::mem::transmute(address) })
            })
            .transpose()?;
        let origins = description
            .resources
            .iter()
            .filter(|resource| resource.op == module.profile.resource_symbol())
            .filter_map(|resource| {
                let path = resource.symbol.as_ref()?;
                let span = resource.path_span?;
                Some((
                    path.clone(),
                    format!("{} @{}..{}", resource.module, span.start, span.end),
                ))
            })
            .collect();
        let mut root = vec![0u64; (state.size as usize).div_ceil(8)];
        let host = Box::new(RefCell::new(AssetHost {
            root: asset_root.to_owned(),
            profile: module.profile,
            admitted: BTreeMap::new(),
            origins,
            scene_identities: BTreeSet::new(),
            retained: [0; 3],
            digest: [0; host::ASSET_DIGEST_BYTES as usize],
            failure: None,
        }));
        let table = Box::new(HostTable::with_assets(
            (&*host as *const RefCell<AssetHost>) as i64,
            asset_call,
        ));
        if bind.is_some() {
            Self::check(open(root.as_mut_ptr() as i64))?;
        }
        let mut guest = Self {
            module,
            root,
            host,
            table,
            release,
        };
        let root = guest.root.as_mut_ptr() as i64;
        if let Some(bind) = bind {
            Self::check(bind(root, (&*guest.table as *const HostTable) as i64))?;
        }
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

    pub(crate) fn camera(&self, name: &str) -> Result<i32, String> {
        self.module.camera(self.root.as_ptr() as i64, name)
    }

    pub(crate) fn replace_module(
        &self,
        id: &str,
        source: &str,
    ) -> Result<Rc<AcAssetModule>, MapError> {
        let module = &self.module;
        let mut sources = module.sources.clone();
        let (_, text) = sources
            .iter_mut()
            .find(|(name, _)| name == id)
            .ok_or_else(|| MapError::new("source.session.module-unknown", id))?;
        *text = source.to_owned();
        let revision = RevisionOutput::new(&module.output_root)?;
        AcAssetModule::build_revision(
            sources,
            &module.entry,
            module.output_root.clone(),
            module.text_runtime.clone(),
            module.profile,
            Some(revision),
        )
    }

    pub(crate) fn tick<T, F>(&mut self, check: F) -> Result<T, MapError>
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

    pub(crate) fn map_files(&self, path: &str) -> Result<Arc<TileMapFiles>, MapError> {
        match self.host.borrow().admitted.get(path) {
            Some(ImportedAsset::Map(files)) => Ok(Arc::clone(files)),
            _ => Err(error(format!("AC package did not admit map {path:?}"))),
        }
    }

    pub(crate) fn scene_files(&self, path: &str) -> Result<Arc<SceneAsset>, MapError> {
        match self.host.borrow().admitted.get(path) {
            Some(ImportedAsset::Scene(files)) => Ok(Arc::clone(files)),
            _ => Err(error(format!("AC package did not admit scene {path:?}"))),
        }
    }

    pub(crate) fn reopen(
        &self,
        asset_root: &Path,
        description: &AgePackageDescription,
    ) -> Result<Self, MapError> {
        Self::open(Rc::clone(&self.module), asset_root, description)
    }
}

impl Drop for AcAssetGuest {
    fn drop(&mut self) {
        (self.release)(self.root.as_mut_ptr() as i64);
    }
}
