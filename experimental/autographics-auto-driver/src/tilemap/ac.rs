//! The Windows AC tile-map guest. The renderer consumes the exact files
//! admitted by the package's machine-code resource initializer.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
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
            &[text],
        )
        .map_err(|failure| error(failure.to_string()))?;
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
        Ok(Rc::new(Self {
            sources,
            entry: entry.into(),
            product,
            receipt,
            loaded,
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
    let (frame, context) = unsafe { (&mut *frame, &mut *(context as *mut AssetHost)) };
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

pub(super) struct AcTileMapGuest {
    module: Rc<AcTileMapModule>,
    root: Vec<u64>,
    host: Box<AssetHost>,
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
        let mut host = Box::new(AssetHost {
            root: asset_root.to_owned(),
            admitted: BTreeMap::new(),
            digest: [0; host::ASSET_DIGEST_BYTES as usize],
            failure: None,
        });
        let table = Box::new(HostTable::with_assets(
            (&mut *host as *mut AssetHost) as i64,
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
        if let Some(failure) = guest.host.failure.take() {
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
        let cell = self
            .module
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
            .module
            .address(&cell.symbol)
            .map_err(|failure| failure.to_string())?;
        // Root field readers borrow the instance and write to caller storage.
        let read: extern "C" fn(i64, i64, i32, i64) -> i32 =
            unsafe { std::mem::transmute(address) };
        let mut value = 0i32;
        let mut status = 0i32;
        let len = read(
            self.root.as_ptr() as i64,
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

    pub(super) fn files(&self, path: &str) -> Result<Arc<TileMapFiles>, MapError> {
        self.host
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
