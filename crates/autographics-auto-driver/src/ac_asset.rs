//! The Windows AC graphics asset guest. The renderer consumes the exact files
//! admitted by the package's machine-code resource initializer.

use std::cell::{Cell, RefCell};
use std::collections::{btree_map::Entry, BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use ace_av::age_gfx::AgeGfxHost;
use ace_av::age_package::{project_deform_model_paths, project_scene_asset_rows};
use ace_av_core::contract::Value;
use ace_av_core::owned_text::StrArena;
use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::age_package::w2::{self, SceneEventArg};
use ace_core::source::age_package::{
    compile_age_package_event_program_with_node, AgePackageDescription, AgeSceneElement, AgeViewExit,
};
use ace_core::source::age_resources::{
    CAP_AGE2D_INPUT, CAP_AGE2D_QUERY, CAP_AGE2D_RESOURCE, CAP_AGE2D_SCENE, CAP_AGE2D_SPRITE,
    CAP_AGE2D_TILEMAP, CAP_AGE3D_LIGHTING_ENV, CAP_AGE3D_MATERIALS_POSTFX, CAP_AGE3D_OPAQUE_PBR,
    CAP_AGE3D_PROCEDURAL_INSTANCING, CAP_AGE3D_RESOURCE, CAP_AGE3D_SCENE_ASSET,
    CAP_AGE3D_TRANSFORM_CLIPS, MODEL3D_GLB_SYMBOL, SCENE_ASSET_LOAD_SYMBOL, TILE_MAP_LOAD_SYMBOL,
};
use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};
use ace_native::acmod::{self, AcmodEntryKind};
use ace_native::acmod_host::{self as host, HostArg, HostFrame, HostTable};
use ace_native::acmod_load::{self, LoadedModule, Receipt, SceneReadKind};
use agp::render2d::tilemap::MapError;
use agp::render2d::tilemap_gpu::TileMapFiles;
use serde::{Deserialize, Serialize};

use crate::authoring::assets::{self, MAX_ASSETS, MAX_GEOMETRY, MAX_JSON, MAX_RAW_TOTAL, MAX_SCENE_ASSETS};
use crate::authoring::gfx_host_arms::{NeutralGfxHost, IMAGE_SYMBOL};
use crate::authoring::gfx_host_port::Image2D;
use crate::authoring::scene_assets::SceneAsset;

mod graphics;

fn error(detail: impl Into<String>) -> MapError {
    MapError::new("age.ac.asset", detail)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AssetProfile {
    Map,
    Topdown,
    Scene,
    Pbr,
    Clips,
    Instancing,
    LightingEnv,
    PostFx,
    Wave2,
    Wave3,
    Model,
    Material,
    Editor,
}

impl AssetProfile {
    pub fn capabilities(self) -> &'static [&'static str] {
        match self {
            Self::Map => &[CAP_AGE2D_TILEMAP],
            Self::Topdown => &[
                CAP_AGE2D_QUERY,
                CAP_AGE2D_INPUT,
                CAP_AGE2D_SCENE,
                CAP_AGE2D_SPRITE,
            ],
            Self::Model => &[CAP_AGE3D_RESOURCE],
            Self::Material => &[CAP_AGE2D_RESOURCE],
            Self::Editor => &[CAP_AGE2D_RESOURCE, CAP_AGE3D_RESOURCE],
            Self::Scene => &[CAP_AGE3D_SCENE_ASSET],
            Self::Pbr => &[CAP_AGE3D_SCENE_ASSET, CAP_AGE3D_OPAQUE_PBR],
            Self::Clips => &[
                CAP_AGE3D_SCENE_ASSET,
                CAP_AGE3D_OPAQUE_PBR,
                CAP_AGE3D_TRANSFORM_CLIPS,
            ],
            Self::Instancing => &[CAP_AGE3D_PROCEDURAL_INSTANCING],
            Self::Wave2 => crate::age_session::WAVE2_CAPABILITIES,
            Self::Wave3 => crate::age_session::WAVE3_CAPABILITIES,
            Self::LightingEnv => &[CAP_AGE3D_PROCEDURAL_INSTANCING, CAP_AGE3D_LIGHTING_ENV],
            Self::PostFx => &[
                CAP_AGE3D_PROCEDURAL_INSTANCING,
                CAP_AGE3D_LIGHTING_ENV,
                CAP_AGE3D_MATERIALS_POSTFX,
            ],
        }
    }

    pub fn resource_symbol(self) -> Option<&'static str> {
        match self {
            Self::Map => Some(TILE_MAP_LOAD_SYMBOL),
            Self::Topdown => Some(IMAGE_SYMBOL),
            Self::Model | Self::Wave2 | Self::Wave3 => Some(MODEL3D_GLB_SYMBOL),
            Self::Scene | Self::Pbr | Self::Clips => Some(SCENE_ASSET_LOAD_SYMBOL),
            Self::Material
            | Self::Editor
            | Self::Instancing
            | Self::LightingEnv
            | Self::PostFx => None,
        }
    }

    pub(crate) fn is_wave2_or_3(self) -> bool {
        matches!(self, Self::Wave2 | Self::Wave3)
    }

    pub(crate) fn admits_resource(self, symbol: &str) -> bool {
        self.resource_symbol() == Some(symbol)
            || (self.is_wave2_or_3() && symbol == SCENE_ASSET_LOAD_SYMBOL)
    }
}

pub struct AcAssetModule {
    pub(crate) sources: Vec<(String, String)>,
    pub(crate) entry: String,
    pub(crate) profile: AssetProfile,
    receipt: Receipt,
    loaded: LoadedModule,
    tick: Option<CandidateEntry>,
    compiler: Option<BuildContext>,
    frozen_assets: Option<AssetManifest>,
    wrote_assets: Cell<bool>,
    // The revision directory can be removed after the library is unmapped.
    _revision: Option<RevisionOutput>,
}

const ASSET_MANIFEST_ABI: &str = "age.ac.assets/1";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AssetManifest {
    abi: String,
    module_sha256: String,
    assets: BTreeMap<String, AssetIdentity>,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct AssetIdentity {
    sha256: String,
    byte_length: usize,
}

#[derive(Clone)]
struct BuildContext {
    output_root: PathBuf,
    support_libs: Vec<PathBuf>,
    hook: Option<String>,
    entry_node: Option<String>,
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
    pub(crate) fn module_sha256(&self) -> &str {
        &self.receipt.module_sha256
    }

    pub fn module_sha256_str(&self) -> &str {
        self.module_sha256()
    }

    /// Prepare once before starting the scene. Each mount gets its own root.
    pub fn build(
        sources: Vec<(String, String)>,
        entry: &str,
        output: &Path,
    ) -> Result<Rc<Self>, MapError> {
        Self::build_with_profile(sources, entry, output, AssetProfile::Map)
    }

    pub fn build_hooked(
        sources: Vec<(String, String)>,
        entry: &str,
        output: &Path,
        hook: &str,
    ) -> Result<Rc<Self>, MapError> {
        Self::build_authored(sources, entry, output, AssetProfile::Map, None, Some(hook))
    }

    pub fn build_topdown(
        sources: Vec<(String, String)>,
        entry: &str,
        entry_node: Option<&str>,
        output: &Path,
        hook: Option<&str>,
    ) -> Result<Rc<Self>, MapError> {
        Self::build_authored(
            sources,
            entry,
            output,
            AssetProfile::Topdown,
            entry_node,
            hook,
        )
    }

    pub fn load_topdown(
        sources: Vec<(String, String)>,
        entry: &str,
        directory: &Path,
    ) -> Result<Rc<Self>, MapError> {
        Self::load_with_profile(sources, entry, directory, AssetProfile::Topdown)
    }

    pub(crate) fn build_with_profile(
        sources: Vec<(String, String)>,
        entry: &str,
        output: &Path,
        profile: AssetProfile,
    ) -> Result<Rc<Self>, MapError> {
        Self::build_authored(sources, entry, output, profile, None, None)
    }

    pub(crate) fn build_authored(
        sources: Vec<(String, String)>,
        entry: &str,
        output: &Path,
        profile: AssetProfile,
        entry_node: Option<&str>,
        hook: Option<&str>,
    ) -> Result<Rc<Self>, MapError> {
        if !cfg!(target_arch = "x86_64") {
            return Err(error("the AC asset player requires Windows x64"));
        }
        let mut support_libs = Vec::new();
        if let Some(text) = std::env::var_os("ACE_TEXT_RUNTIME_LIB").map(PathBuf::from) {
            let text = text
                .canonicalize()
                .map_err(|failure| error(failure.to_string()))?;
            support_libs.push(text);
        } else if !matches!(
            profile,
            AssetProfile::Instancing
            | AssetProfile::LightingEnv
            | AssetProfile::PostFx
            | AssetProfile::Wave2
            | AssetProfile::Wave3
        ) {
            return Err(error(
                "ACE_TEXT_RUNTIME_LIB must name a prepared text runtime",
            ));
        }
        std::fs::create_dir_all(output).map_err(|failure| error(failure.to_string()))?;
        let output = output
            .canonicalize()
            .map_err(|failure| error(failure.to_string()))?;
        if let Some(collections) = std::env::var_os("ACE_COLLECTIONS_RUNTIME_INPROCESS_LIB") {
            support_libs.push(PathBuf::from(collections));
        }
        let compiler = BuildContext {
            output_root: output,
            support_libs,
            hook: hook.map(str::to_owned),
            entry_node: entry_node.map(str::to_owned),
        };
        Self::build_revision(sources, entry, compiler, profile, None)
    }

    /// Load a prebuilt map after verifying every authored module.
    pub fn load(
        sources: Vec<(String, String)>,
        entry: &str,
        directory: &Path,
    ) -> Result<Rc<Self>, MapError> {
        Self::load_with_profile(sources, entry, directory, AssetProfile::Map)
    }

    pub(crate) fn load_with_profile(
        sources: Vec<(String, String)>,
        entry: &str,
        directory: &Path,
        profile: AssetProfile,
    ) -> Result<Rc<Self>, MapError> {
        Self::load_with_node(sources, entry, directory, profile, None)
    }

    pub(crate) fn load_with_node(
        sources: Vec<(String, String)>,
        entry: &str,
        directory: &Path,
        profile: AssetProfile,
        entry_node: Option<&str>,
    ) -> Result<Rc<Self>, MapError> {
        if !cfg!(target_arch = "x86_64") {
            return Err(error("the AC asset player requires Windows x64"));
        }
        if Path::new(entry).file_name().and_then(|name| name.to_str()) != Some(entry) {
            return Err(error("invalid AC package entry file name"));
        }
        let directory = directory
            .canonicalize()
            .map_err(|failure| error(failure.to_string()))?;
        let receipt = std::fs::read_to_string(directory.join(format!("{entry}.acmod.json")))
            .map_err(|failure| error(failure.to_string()))?;
        let receipt = acmod_load::parse_receipt(&receipt)
            .map_err(|failure| error(failure.to_string()))?;
        if profile.is_wave2_or_3() {
            let node = entry_node.ok_or_else(|| error("AC Wave 2 requires a checked entry node"))?;
            let program = compile_age_package_event_program_with_node(
                &Self::asset_inputs(&sources),
                &format!("app::{entry}"),
                LegacyWidgetAlias::Reject,
                &Self::asset_capabilities(profile, false),
                None,
                true,
                Some(node),
            )
            .map_err(|diagnostics| error(format!("AC Wave 2 event projection: {diagnostics:?}")))?;
            receipt
                .verify_wave2_reads(&program)
                .map_err(|failure| error(failure.to_string()))?;
        }
        let path = directory.join(format!("{entry}.acmod.dll"));
        let manifest = std::fs::read(directory.join(format!("{entry}.ac-assets.json")))
            .map_err(|failure| error(failure.to_string()))?;
        let manifest: AssetManifest = serde_json::from_slice(&manifest)
            .map_err(|failure| error(format!("invalid AC asset manifest: {failure}")))?;
        Self::load_product(
            sources,
            entry,
            profile,
            &path,
            receipt,
            None,
            None,
            Some(manifest),
        )
    }

    fn asset_inputs(sources: &[(String, String)]) -> Vec<PackageModuleInput> {
        sources.iter().map(|(id, source)| PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: id.clone(),
            source: source.clone(),
            provider: None,
        }).collect()
    }

    fn asset_capabilities(profile: AssetProfile, hook: bool) -> Vec<String> {
        let mut capabilities: Vec<_> = [PACKAGES_CAPABILITY, "ac.runtime.text.v1"]
            .into_iter()
            .chain(profile.capabilities().iter().copied())
            .map(str::to_owned)
            .collect();
        if hook && !matches!(profile, AssetProfile::Topdown) {
            capabilities.extend(
                [CAP_AGE2D_QUERY, CAP_AGE2D_INPUT, CAP_AGE2D_SCENE, CAP_AGE2D_SPRITE]
                    .map(str::to_owned),
            );
        }
        capabilities
    }

    fn build_revision(
        sources: Vec<(String, String)>,
        entry: &str,
        compiler: BuildContext,
        profile: AssetProfile,
        mut revision: Option<RevisionOutput>,
    ) -> Result<Rc<Self>, MapError> {
        let output = revision
            .as_ref()
            .map_or(&compiler.output_root, |revision| &revision.path);
        let inputs = Self::asset_inputs(&sources);
        let capabilities = Self::asset_capabilities(profile, compiler.hook.is_some());
        let product = if let Some(entry_node) = compiler.entry_node.as_deref() {
            acmod::build_root_package_with_node(
                &inputs,
                &format!("app::{entry}"),
                Some(entry_node),
                LegacyWidgetAlias::Reject,
                &capabilities,
                output,
                &compiler.support_libs,
                compiler.hook.as_deref(),
            )
        } else {
            acmod::build_root_package_with_hook(
                &inputs,
                &format!("app::{entry}"),
                LegacyWidgetAlias::Reject,
                &capabilities,
                output,
                &compiler.support_libs,
                compiler.hook.as_deref(),
            )
        }
        .map_err(|failure| error(failure.to_string()))?;
        if let Some(revision) = &mut revision {
            revision.files = Some((product.module_path.clone(), product.receipt_path.clone()));
        }
        Self::load_product(
            sources,
            entry,
            profile,
            &product.module_path,
            acmod_load::parse_receipt(&product.receipt_json)
                .map_err(|failure| error(failure.to_string()))?,
            Some(compiler),
            revision,
            None,
        )
    }

    fn load_product(
        sources: Vec<(String, String)>,
        entry: &str,
        profile: AssetProfile,
        path: &Path,
        receipt: Receipt,
        compiler: Option<BuildContext>,
        revision: Option<RevisionOutput>,
        frozen_assets: Option<AssetManifest>,
    ) -> Result<Rc<Self>, MapError> {
        if receipt.state.is_none() {
            return Err(error("AC asset products require a state root"));
        }
        let modules: Vec<_> = sources
            .iter()
            .map(|(id, source)| (format!("app::{id}"), source.as_str()))
            .collect();
        receipt
            .verify_package_sources(&format!("app::{entry}"), &modules)
            .map_err(|failure| error(failure.to_string()))?;
        if frozen_assets.as_ref().is_some_and(|manifest| {
            manifest.abi != ASSET_MANIFEST_ABI || manifest.module_sha256 != receipt.module_sha256
        }) {
            return Err(error(
                "prebuilt AC asset manifest does not match the module",
            ));
        }
        if let Some(binding) = &receipt.host {
            if !binding.bind_before_init()
                || !binding.services.iter().all(|service| {
                    profile.admits_resource(&service.symbol)
                        || (matches!(profile, AssetProfile::Map) && receipt.graphics_hook.is_some()
                            || matches!(profile, AssetProfile::Topdown))
                            && host::graphics_service_id(&service.symbol).is_some()
                })
            {
                return Err(error("unexpected AC asset host services"));
            }
        }
        let loaded =
            LoadedModule::load(path, &receipt).map_err(|failure| error(failure.to_string()))?;
        let mut module = Self {
            sources,
            entry: entry.into(),
            profile,
            receipt,
            loaded,
            tick: None,
            compiler,
            frozen_assets,
            wrote_assets: Cell::new(false),
            _revision: revision,
        };
        if matches!(profile, AssetProfile::Map | AssetProfile::Topdown) {
            if module
                .receipt
                .entries
                .iter()
                .any(|entry| entry.message.as_deref() == Some("Life.Tick"))
            {
                module.tick = Some(module.candidate_entry("Life.Tick")?);
            } else if module.receipt.graphics_hook.is_some() {
                let entry = module.address(ace_native::acmod_state::GRAPHICS_CANDIDATE_SYMBOL)?;
                // A verified hook receipt also names its graphics-only epoch.
                module.tick = Some(unsafe { std::mem::transmute(entry) });
            }
        }
        Ok(Rc::new(module))
    }

    pub fn graphics_hook(&self) -> Option<&str> {
        self.receipt.graphics_hook.as_deref()
    }

    fn bind_asset_identities(&self, host: &AssetHost) -> Result<(), MapError> {
        if self.frozen_assets.is_none() && (self._revision.is_some() || self.wrote_assets.get()) {
            return Ok(());
        }
        let assets: BTreeMap<_, _> = host
            .admitted
            .iter()
            .map(|(path, asset)| (path.clone(), asset.identity()))
            .collect();
        if let Some(frozen) = &self.frozen_assets {
            if assets != frozen.assets {
                return Err(error("prebuilt AC asset closure differs from the manifest"));
            }
        } else if let Some(compiler) = &self.compiler {
            let path = compiler
                .output_root
                .join(format!("{}.ac-assets.json", self.entry));
            let manifest = AssetManifest {
                abi: ASSET_MANIFEST_ABI.to_owned(),
                module_sha256: self.receipt.module_sha256.clone(),
                assets,
            };
            let contents = serde_json::to_vec_pretty(&manifest)
                .map_err(|failure| error(failure.to_string()))?;
            let staged = path.with_extension(format!("{}.tmp", std::process::id()));
            std::fs::write(&staged, contents).map_err(|failure| error(failure.to_string()))?;
            let published = std::fs::rename(&staged, &path);
            if published.is_err() {
                let _ = std::fs::remove_file(&staged);
            }
            published.map_err(|failure| error(failure.to_string()))?;
            self.wrote_assets.set(true);
        }
        Ok(())
    }

    fn address(&self, symbol: &str) -> Result<*const (), MapError> {
        let export = self
            .loaded
            .symbol(symbol)
            .map_err(|failure| error(failure.to_string()))?;
        // The loaded module is retained by every guest that uses an export.
        Ok(unsafe { export.address() })
    }

    fn candidate_entry(&self, message: &str) -> Result<CandidateEntry, MapError> {
        self.handler_entry(message)?
            .0
            .ok_or_else(|| error(format!("missing AC candidate entry for {message:?}")))
    }

    fn handler_entry(&self, message: &str) -> Result<(Option<CandidateEntry>, RootEntry), MapError> {
        let (ordinal, entry) = self
            .receipt
            .entries
            .iter()
            .enumerate()
            .find(|(_, entry)| {
                entry.kind == AcmodEntryKind::Handler && entry.message.as_deref() == Some(message)
            })
            .ok_or_else(|| error(format!("unknown AC scene message {message:?}")))?;
        if entry.params != ["i64"] || entry.result != ["i32"] {
            return Err(error(format!(
                "unsupported AC scene message frame {message:?}"
            )));
        }
        let direct: RootEntry =
            unsafe { std::mem::transmute(self.address(&self.receipt.entry_symbols[ordinal])?) };
        let candidate = self.receipt.candidate_symbols[ordinal]
            .as_deref()
            .map(|symbol| {
                // The source and receipt agree on the root-only handler and candidate ABI.
                Ok::<CandidateEntry, MapError>(unsafe { std::mem::transmute(self.address(symbol)?) })
            })
            .transpose()?;
        Ok((candidate, direct))
    }

    fn wave2_candidate(&self, message: &str) -> Result<Option<Wave2CandidateEntry>, MapError> {
        let Some((ordinal, entry)) = self.receipt.entries.iter().enumerate().find(|(_, entry)| {
            entry.kind == AcmodEntryKind::Handler && entry.message.as_deref() == Some(message)
        }) else {
            return Ok(None);
        };
        if entry.payload.is_empty() {
            return Ok(None);
        }
        let expected = ace_native::acmod_state::wave2_candidate_symbol(ordinal as u32);
        if !self.profile.is_wave2_or_3()
            || self.receipt.candidate_symbols[ordinal].as_deref() != Some(expected.as_str())
            || !w2::matches_event_payload(message, &entry.payload)
        {
            return Err(error(format!(
                "invalid AC Wave 2 scene message {message:?}"
            )));
        }
        // The verified receipt pairs this symbol with the Wave 2 candidate ABI.
        Ok(Some(unsafe {
            std::mem::transmute(self.address(&expected)?)
        }))
    }

    fn camera(&self, root: i64, name: &str) -> Result<i32, String> {
        let cell = self
            .receipt
            .cells
            .iter()
            .find(|cell| {
                cell.name == name
                    && cell.width == 4
                    && matches!(cell.type_name.as_str(), "int" | "i32")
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

    fn read_f32(&self, root: i64, name: &str) -> Result<f32, String> {
        let cell = self
            .receipt
            .cells
            .iter()
            .find(|cell| {
                cell.name == name
                    && cell.width == 4
                    && matches!(cell.type_name.as_str(), "float" | "f32")
            })
            .ok_or_else(|| format!("missing AC float field {name:?}"))?;
        let address = self
            .address(&cell.symbol)
            .map_err(|failure| failure.to_string())?;
        let read: extern "C" fn(i64, i64, i32, i64) -> i32 =
            unsafe { std::mem::transmute(address) };
        let mut bits = 0u32;
        let mut status = 0i32;
        let len = read(
            root,
            (&mut bits as *mut u32) as i64,
            4,
            (&mut status as *mut i32) as i64,
        );
        if len != 4 || status != 0 {
            return Err(format!(
                "AC float {name:?} returned {len} bytes, status {status}"
            ));
        }
        Ok(f32::from_bits(bits))
    }

    pub fn table_abi(&self) -> Option<&str> {
        self.receipt
            .host
            .as_ref()
            .map(|host| host.table_abi.as_str())
    }

    pub fn cell_names(&self) -> Vec<String> {
        self.receipt
            .cells
            .iter()
            .map(|cell| cell.name.clone())
            .collect()
    }
}

pub(crate) struct AssetHost {
    pub(crate) root: PathBuf,
    pub(crate) profile: AssetProfile,
    pub(crate) admitted: BTreeMap<String, ImportedAsset>,
    pub(crate) origins: BTreeMap<String, String>,
    pub(crate) scene_identities: BTreeSet<String>,
    pub(crate) animated_paths: BTreeSet<String>,
    pub(crate) retained: [usize; 3],
    pub(crate) digest: [u8; host::ASSET_DIGEST_BYTES as usize],
    pub(crate) failure: Option<MapError>,
    pub(crate) graphics: Option<Box<dyn AgeGfxHost>>,
}

pub(crate) struct AssetCheckpoint {
    admitted: BTreeMap<String, ImportedAsset>,
    identities: BTreeSet<String>,
    retained: [usize; 3],
}

impl AssetHost {
    pub(crate) fn checkpoint(&self) -> AssetCheckpoint {
        AssetCheckpoint {
            admitted: self.admitted.clone(),
            identities: self.scene_identities.clone(),
            retained: self.retained,
        }
    }

    pub(crate) fn restore(&mut self, previous: AssetCheckpoint) {
        self.admitted = previous.admitted;
        self.scene_identities = previous.identities;
        self.retained = previous.retained;
    }
}

#[derive(Clone)]
pub(crate) enum ImportedAsset {
    Map(Arc<TileMapFiles>),
    Image(Image2D),
    Scene(Arc<SceneAsset>),
    Model(Arc<assets::Asset>),
}

impl ImportedAsset {
    fn identity(&self) -> AssetIdentity {
        match self {
            Self::Map(files) => AssetIdentity {
                sha256: files
                    .asset
                    .sha256()
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect(),
                byte_length: files.asset.byte_length(),
            },
            Self::Image(image) => AssetIdentity {
                sha256: image.sha256.clone(),
                byte_length: image.byte_length as usize,
            },
            Self::Scene(asset) => AssetIdentity {
                sha256: asset.identity.closure_sha256.clone(),
                byte_length: asset.identity.byte_length,
            },
            Self::Model(asset) => AssetIdentity {
                sha256: asset.identity.sha256.clone(),
                byte_length: asset.identity.byte_length,
            },
        }
    }
}

pub(crate) fn model_registry(admitted: &BTreeMap<String, ImportedAsset>) -> assets::Registry {
    admitted
        .values()
        .filter_map(|asset| match asset {
            ImportedAsset::Model(model) => Some((model.identity.key(), Arc::clone(model))),
            _ => None,
        })
        .collect()
}

pub(crate) fn wave2_deform_paths(
    description: &AgePackageDescription,
) -> Result<BTreeSet<String>, MapError> {
    let (index, _) = description
        .components
        .iter()
        .enumerate()
        .find(|(_, component)| {
            component.module == description.entry && component.exits.contains(&AgeViewExit::View3d)
        })
        .ok_or_else(|| error("Wave 2 package requires a view-3d root"))?;
    project_deform_model_paths(description, index).map_err(error)
}

fn model_path(root: &Path, declared: &str) -> Result<PathBuf, MapError> {
    // A Gallery closure sits directly under the product directory. A source
    // may name a sibling asset, but no path component may escape the product.
    let mut relative = PathBuf::from("closure");
    for component in Path::new(declared).components() {
        match component {
            Component::Normal(name) if !name.to_string_lossy().contains(':') => relative.push(name),
            Component::CurDir => {}
            Component::ParentDir if relative.pop() => {}
            _ => return Err(error("model3d.glb path escapes the product")),
        }
    }
    if relative
        .extension()
        .and_then(|extension| extension.to_str())
        != Some("glb")
    {
        return Err(error("model3d.glb requires a .glb file"));
    }
    let path = root.join(relative);
    assets::regular_path(&path, false).map_err(error)?;
    Ok(path)
}

impl AssetHost {
    fn load_image(&mut self, path: &str) -> Result<Image2D, MapError> {
        let image = NeutralGfxHost::new(Vec::new(), &self.root)
            .image_png(path)
            .map_err(|fault| MapError::new(fault.code, fault.message))?;
        self.admitted
            .insert(path.to_owned(), ImportedAsset::Image(image.clone()));
        self.digest.copy_from_slice(image.sha256.as_bytes());
        Ok(image)
    }

    fn load(&mut self, path: &str) -> Result<HostArg, MapError> {
        let count = self.admitted.len();
        let models = if matches!(self.profile, AssetProfile::Model) {
            model_registry(&self.admitted)
        } else {
            assets::Registry::default()
        };
        let files = match self.admitted.entry(path.to_owned()) {
            Entry::Occupied(asset) => asset.into_mut(),
            Entry::Vacant(asset) => {
                let files = match self.profile {
                    AssetProfile::Map => {
                        ImportedAsset::Map(Arc::new(TileMapFiles::load(&self.root, path)?))
                    }
                    AssetProfile::Scene
                    | AssetProfile::Pbr
                    | AssetProfile::Clips
                    | AssetProfile::Wave2
                    | AssetProfile::Wave3 => {
                        if count >= MAX_SCENE_ASSETS {
                            return Err(error("resource limit: mounted scene asset count"));
                        }
                        let host = NeutralGfxHost::new(Vec::new(), &self.root);
                        let imported = if self.profile.is_wave2_or_3() {
                            if !self.origins.contains_key(path) {
                                return Err(error("Wave 2 model requires a declared GLB path"));
                            }
                            if self.animated_paths.contains(path) {
                                SceneAsset::load_deformable(&self.root, path)
                            } else {
                                SceneAsset::load(&self.root, path)
                            }
                        } else if self.animated_paths.contains(path) {
                            host.animated_scene_asset(path)
                        } else {
                            host.scene_asset(path)
                        }
                        .map_err(error)?;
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
                    AssetProfile::Model => {
                        if !self.origins.contains_key(path) || count >= MAX_ASSETS {
                            return Err(error("model3d.glb needs a bounded declared path"));
                        }
                        let file = model_path(&self.root, path)?;
                        let bytes = assets::read_blob(&file).map_err(error)?;
                        let model = assets::decode_in(bytes, None, &models).map_err(error)?;
                        ImportedAsset::Model(model)
                    }
                    AssetProfile::Material
                    | AssetProfile::Editor
                    | AssetProfile::Topdown
                    | AssetProfile::Instancing
                    | AssetProfile::LightingEnv
                    | AssetProfile::PostFx => {
                        return Err(error("this AC static project has no file imports"))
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
            ImportedAsset::Image(image) => {
                self.digest.copy_from_slice(image.sha256.as_bytes());
                image.byte_length as usize
            }
            ImportedAsset::Scene(files) => {
                self.digest
                    .copy_from_slice(files.identity.closure_sha256.as_bytes());
                files.identity.byte_length
            }
            ImportedAsset::Model(model) => {
                self.digest
                    .copy_from_slice(model.identity.sha256.as_bytes());
                model.identity.byte_length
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

pub(crate) unsafe extern "system" fn asset_call(
    context: i64,
    service: u32,
    _sequence: u32,
    frame: *mut HostFrame,
) -> i32 {
    if frame.is_null() || context == 0 {
        return host::ST_FRAME;
    }
    // Only this module's synchronous call can reach the pinned host.
    let context = unsafe { &*(context as *const RefCell<AssetHost>) };
    let Ok(mut context) = context.try_borrow_mut() else {
        return host::ST_REENTRY;
    };
    if let Some(spec) = host::SERVICES
        .get(service as usize)
        .filter(|spec| spec.shape == host::Shape::Graphics)
    {
        let Some(provider) = context.graphics.as_mut() else {
            return host::ST_UNBOUND;
        };
        // Only graphics IDs use the extended frame. Earlier services take
        // the original frame even when the instance binds table/3.
        let frame = unsafe { &mut *frame.cast::<host::GraphicsFrame>() };
        return match unsafe { graphics::dispatch(&mut **provider, spec.symbol, frame) } {
            Ok(()) => 0,
            Err(fault) => {
                let status = if fault.code == "credits" {
                    host::ST_BUDGET
                } else {
                    host::ST_HOST_FAILURE
                };
                context.failure = Some(MapError::new(
                    "tilemap.gfx-hook",
                    format!("age-gfx.{}: {}", fault.code, fault.message),
                ));
                status
            }
        };
    }
    if !host::SERVICES.get(service as usize).is_some_and(|spec| {
        context.profile.admits_resource(spec.symbol)
    }) {
        return host::ST_FRAME;
    }
    if host::SERVICES
        .get(service as usize)
        .is_some_and(|spec| spec.shape == host::Shape::Image2DIdentity)
    {
        let iframe = unsafe { &mut *frame.cast::<host::Image2DFrame>() };
        let argument = iframe.args[0];
        if iframe.argc != 1 || argument.kind != 1 || argument.a == 0 || argument.b > 64 * 1024 {
            return host::ST_FRAME;
        }
        let bytes =
            unsafe { std::slice::from_raw_parts(argument.a as *const u8, argument.b as usize) };
        let Ok(path) = std::str::from_utf8(bytes) else {
            return host::ST_FRAME;
        };
        return match context.load_image(path) {
            Ok(image) => {
                iframe.out = HostArg {
                    kind: host::IMAGE2D_IDENTITY_RESULT,
                    a: context.digest.as_ptr() as u64,
                    b: image.byte_length as u64,
                };
                iframe.width = image.width as u32;
                iframe.height = image.height as u32;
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
        };
    }
    let frame = unsafe { &mut *frame };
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
type Wave2CandidateEntry = extern "C" fn(i64, i64, i32, i64, i64) -> i32;

pub(crate) struct CandidateState<'a> {
    module: &'a AcAssetModule,
    host: &'a RefCell<AssetHost>,
    root: i64,
}

impl CandidateState<'_> {
    pub(crate) fn camera(&self, name: &str) -> Result<i32, String> {
        self.module.camera(self.root, name)
    }

    pub(crate) fn run_graphics_hook(&self, provider: Box<dyn AgeGfxHost>) -> Result<(), MapError> {
        let address = self
            .module
            .address(ace_native::acmod_state::GRAPHICS_HOOK_SYMBOL)?;
        // The loader verified the hook's scalar copy-out export.
        let hook: extern "C" fn(i64, i64, i32) -> i32 = unsafe { std::mem::transmute(address) };
        self.host.borrow_mut().graphics = Some(provider);
        let mut ignored = 0u32;
        let status = hook(self.root, (&mut ignored as *mut u32) as i64, 4);
        let mut host = self.host.borrow_mut();
        host.graphics = None;
        if let Some(fault) = host.failure.take() {
            return Err(fault);
        }
        if status != 4 {
            let name = ace_native::acmod_state::status_name(status).unwrap_or("invalid result");
            return Err(MapError::new(
                "tilemap.gfx-hook",
                format!("{name} ({status})"),
            ));
        }
        Ok(())
    }

    pub(crate) fn scene_value(
        &self,
        row: &str,
        attr: &str,
        axis: Option<usize>,
    ) -> Result<Value, String> {
        let read = self
            .module
            .receipt
            .scene_reads
            .iter()
            .find(|read| (read.row.as_str(), read.attr.as_str(), read.axis) == (row, attr, axis))
            .ok_or_else(|| format!("missing AC scene evaluator {row}.{attr}[{axis:?}]"))?;
        let address = self
            .module
            .address(&read.symbol)
            .map_err(|error| error.to_string())?;
        // The verified scene read copies the scalar or owned text to the host.
        let call: extern "C" fn(i64, i64, i32) -> i32 = unsafe { std::mem::transmute(address) };
        let mut bytes = [0u8; 128];
        let n = call(self.root, bytes.as_mut_ptr() as i64, bytes.len() as i32);
        if read.kind == SceneReadKind::Text {
            if let Ok(len) = usize::try_from(n) {
                if let Some(text) = bytes.get(..len) {
                    return Ok(Value::Str(StrArena::new().alloc(text)));
                }
            }
            if let Some(cap) = n
                .checked_neg()
                .and_then(|cap| usize::try_from(cap).ok())
                .filter(|cap| *cap > bytes.len() && *cap <= MAX_JSON)
            {
                let mut text = vec![0u8; cap];
                let copied = call(self.root, text.as_mut_ptr() as i64, cap as i32);
                if copied == cap as i32 {
                    return Ok(Value::Str(StrArena::new().alloc(&text)));
                }
            }
            return Err(format!(
                "AC text evaluator returned invalid length or status {n}"
            ));
        }
        if n != 4 {
            if let Some(name) = ace_native::acmod_state::status_name(n) {
                return Err(format!("AC scalar evaluator: {name} ({n})"));
            }
            return Err(format!(
                "AC scalar evaluator returned invalid length or status {n}"
            ));
        }
        let word = i32::from_le_bytes(bytes[..4].try_into().expect("four-byte carrier"));
        match read.kind {
            SceneReadKind::Int => Ok(Value::I32(word)),
            SceneReadKind::Float => Ok(Value::F32(f32::from_bits(word as u32))),
            SceneReadKind::Bool if word == 0 || word == 1 => Ok(Value::Bool(word != 0)),
            _ => Err("invalid AC scene value carrier".into()),
        }
    }

    pub(crate) fn batch_values(
        &self,
        row: &str,
        attr: &str,
        count: usize,
        t: f32,
        width: usize,
    ) -> Result<Vec<Vec<f32>>, String> {
        let read = self
            .module
            .receipt
            .batch_reads
            .iter()
            .find(|read| read.row == row && read.attr == attr)
            .ok_or_else(|| format!("missing AC batch evaluator {row}.{attr}"))?;
        if read.width != width {
            return Err(format!(
                "AC batch evaluator {row}.{attr} width {} does not match expected {width}",
                read.width
            ));
        }
        let byte_len = width
            .checked_mul(4)
            .filter(|b| *b <= i32::MAX as usize)
            .ok_or_else(|| format!("AC batch evaluator {row}.{attr} width overflow"))?;
        let address = self
            .module
            .address(&read.symbol)
            .map_err(|error| error.to_string())?;
        let call: extern "C" fn(i64, i32, i32, i64, i32) -> i32 =
            unsafe { std::mem::transmute(address) };
        let t_bits = t.to_bits() as i32;
        let mut rows = Vec::with_capacity(count);
        let mut buf = vec![0u8; byte_len];
        for i in 0..count {
            let i_arg =
                i32::try_from(i).map_err(|_| format!("AC batch index {i} exceeds i32::MAX"))?;
            let n = call(
                self.root,
                i_arg,
                t_bits,
                buf.as_mut_ptr() as i64,
                byte_len as i32,
            );
            if n != byte_len as i32 {
                if let Some(name) = ace_native::acmod_state::status_name(n) {
                    return Err(format!("AC batch evaluator {row}.{attr}[{i}]: {name} ({n})"));
                }
                return Err(format!(
                    "AC batch evaluator {row}.{attr}[{i}] returned invalid length or status {n}"
                ));
            }
            let vals = buf
                .chunks_exact(4)
                .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect();
            rows.push(vals);
        }
        Ok(rows)
    }

    pub(crate) fn scene_files(
        &self,
        path: &str,
        animated: bool,
    ) -> Result<Arc<SceneAsset>, String> {
        match self.host.borrow().admitted.get(path) {
            Some(ImportedAsset::Scene(files)) if files.animation.is_some() == animated => {
                Ok(Arc::clone(files))
            }
            Some(ImportedAsset::Scene(_)) => {
                Err("unsupported: animations require explicit node animation profile".into())
            }
            _ => Err(format!("AC package did not admit scene {path:?}")),
        }
    }
}

struct CandidateCall<'a, F, T> {
    module: &'a AcAssetModule,
    host: &'a RefCell<AssetHost>,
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
        let candidate = check(CandidateState {
            module: call.module,
            host: call.host,
            root,
        })?;
        if call.module.frozen_assets.is_some() {
            call.module.bind_asset_identities(&call.host.borrow())?;
        }
        Ok(candidate)
    }))
    .unwrap_or_else(|_| Err(error("graphics candidate validation panicked")));
    let status = if result.is_ok() { 0 } else { host::ST_DENIED };
    call.result = Some(result);
    status
}

struct AcGraphicsGuard<'a>(&'a RefCell<AssetHost>);
impl Drop for AcGraphicsGuard<'_> {
    fn drop(&mut self) {
        self.0.borrow_mut().graphics = None;
    }
}

pub struct AcAssetGuest {
    module: Rc<AcAssetModule>,
    root: Vec<u64>,
    host: Box<RefCell<AssetHost>>,
    table: Box<HostTable>,
    release: RootEntry,
    checkpoint: Option<extern "C" fn(i64, i64) -> i32>,
}

struct AcRootCheckpoint {
    root: Vec<u64>,
    release: RootEntry,
}

impl Drop for AcRootCheckpoint {
    fn drop(&mut self) {
        (self.release)(self.root.as_mut_ptr() as i64);
    }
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
            .receipt
            .entries
            .iter()
            .find(|entry| {
                entry.kind == AcmodEntryKind::Init
                    && entry.params == ["i64"]
                    && entry.result == ["i32"]
            })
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
            .filter(|resource| module.profile.admits_resource(&resource.op))
            .filter_map(|resource| {
                let path = resource.symbol.as_ref()?;
                let span = resource.path_span?;
                Some((
                    path.clone(),
                    format!("{} @{}..{}", resource.module, span.start, span.end),
                ))
            })
            .collect();
        let mut animated_paths = BTreeSet::new();
        let mut checkpoint = None;
        if module.profile.is_wave2_or_3() {
            let symbol = state
                .wave2_checkpoint
                .as_deref()
                .ok_or_else(|| error("ac.wave2.checkpoint: missing state checkpoint"))?;
            // The verified receipt pins this export to the two-root frame.
            checkpoint = Some(unsafe { std::mem::transmute(module.address(symbol)?) });
            let view = description
                .components
                .iter()
                .find(|component| {
                    component.module == description.entry
                        && component.exits.contains(&AgeViewExit::View3d)
                })
                .ok_or_else(|| error("Wave 2 package requires a view-3d root"))?;
            let source = module
                .sources
                .iter()
                .find(|(id, _)| id == &module.entry)
                .ok_or_else(|| error("missing Wave 2 entry source"))?;
            module
                .receipt
                .verify_root_component(Some(&view.name), &source.1)
                .map_err(|failure| error(failure.to_string()))?;
            for msg in &view.handler_msgs {
                let entry = module
                    .receipt
                    .entries
                    .iter()
                    .find(|entry| {
                        entry.kind == AcmodEntryKind::Handler
                            && entry.message.as_deref() == Some(msg)
                    })
                    .ok_or_else(|| error(format!("missing AC Wave 2 scene message {msg:?}")))?;
                if w2::is_scene_event(msg) && !entry.payload.is_empty() {
                    module.wave2_candidate(msg)?;
                }
            }
            animated_paths = wave2_deform_paths(description)?;
        } else if matches!(module.profile, AssetProfile::Clips) {
            if let Some((index, component)) =
                description
                    .components
                    .iter()
                    .enumerate()
                    .find(|(_, component)| {
                        component.module == description.entry
                            && component.exits.contains(&AgeViewExit::View3d)
                    })
            {
                for row in project_scene_asset_rows(description, index).map_err(error)? {
                    if component.scene.iter().any(|element| {
                        element.name == row.name && matches!(&element.element, AgeSceneElement::SceneAsset(projection) if projection.has_clip)
                    }) {
                        animated_paths.insert(row.path);
                    }
                }
            }
        }
        let mut root = vec![0u64; (state.size as usize).div_ceil(8)];
        let host = Box::new(RefCell::new(AssetHost {
            root: asset_root.to_owned(),
            profile: module.profile,
            admitted: BTreeMap::new(),
            origins,
            scene_identities: BTreeSet::new(),
            animated_paths,
            retained: [0; 3],
            digest: [0; host::ASSET_DIGEST_BYTES as usize],
            failure: None,
            graphics: None,
        }));
        let context = (&*host as *const RefCell<AssetHost>) as i64;
        let table = Box::new(
            match module
                .receipt
                .host
                .as_ref()
                .map(|host| host.table_abi.as_str())
            {
                Some(host::INSTANCE_DISPATCH_TABLE_ABI_NAME) => {
                    HostTable::with_instance_dispatch(context, asset_call)
                }
                Some(host::IMAGE_TABLE_ABI_NAME) => {
                    HostTable::with_image_assets(context, asset_call)
                }
                Some(host::MODEL_TABLE_ABI_NAME) => {
                    HostTable::with_model_assets(context, asset_call)
                }
                Some(host::GRAPHICS_TABLE_ABI_NAME) => {
                    HostTable::with_graphics(context, asset_call)
                }
                _ => HostTable::with_assets(context, asset_call),
            },
        );
        if bind.is_some() {
            Self::check(open(root.as_mut_ptr() as i64))?;
        }
        let mut guest = Self {
            module,
            root,
            host,
            table,
            release,
            checkpoint,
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
        guest.module.bind_asset_identities(&guest.host.borrow())?;
        Ok(guest)
    }

    fn check(status: i32) -> Result<(), MapError> {
        if status == 0 {
            Ok(())
        } else {
            Err(error(format!(
                "{} ({status})",
                ace_native::acmod_state::status_name(status).unwrap_or("ac.state.failure")
            )))
        }
    }

    pub(crate) fn with_wave2_checkpoint<T>(
        &mut self,
        operation: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let checkpoint = self.checkpoint.ok_or("ac.wave2.checkpoint: missing export")?;
        let mut previous = AcRootCheckpoint {
            root: vec![0; self.root.len()],
            release: self.release,
        };
        let status = checkpoint(
            self.root.as_mut_ptr() as i64,
            previous.root.as_mut_ptr() as i64,
        );
        Self::check(status).map_err(|error| format!("ac.wave2.checkpoint: {error}"))?;
        let assets = self.host.borrow().checkpoint();
        let result = operation(self);
        if result.is_err() {
            std::mem::swap(&mut self.root, &mut previous.root);
            self.host.borrow_mut().restore(assets);
        }
        result
    }

    pub(crate) fn model_registry(&self) -> assets::Registry {
        model_registry(&self.host.borrow().admitted)
    }

    pub(crate) fn model_at(&self, path: &str) -> Option<Arc<assets::Asset>> {
        match self.host.borrow().admitted.get(path) {
            Some(ImportedAsset::Model(model)) => Some(Arc::clone(model)),
            _ => None,
        }
    }

    pub(crate) fn module_sha256(&self) -> &str {
        &self.module.receipt.module_sha256
    }

    pub(crate) fn camera(&self, name: &str) -> Result<i32, String> {
        self.module.camera(self.root.as_ptr() as i64, name)
    }

    pub(crate) fn graphics_hook(&self) -> Option<&str> {
        self.module.graphics_hook()
    }

    pub(crate) fn state(&self) -> CandidateState<'_> {
        CandidateState {
            module: &self.module,
            host: &self.host,
            root: self.root.as_ptr() as i64,
        }
    }

    pub(crate) fn replace_module(
        &self,
        id: &str,
        source: &str,
    ) -> Result<Rc<AcAssetModule>, MapError> {
        let module = &self.module;
        let compiler = module
            .compiler
            .as_ref()
            .ok_or_else(|| error("prebuilt AC module cannot compile source edits"))?;
        let mut sources = module.sources.clone();
        let (_, text) = sources
            .iter_mut()
            .find(|(name, _)| name == id)
            .ok_or_else(|| MapError::new("source.session.module-unknown", id))?;
        *text = source.to_owned();
        let revision = RevisionOutput::new(&compiler.output_root)?;
        AcAssetModule::build_revision(
            sources,
            &module.entry,
            compiler.clone(),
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
            return check(self.state());
        };
        self.candidate(tick, root, check)
    }

    pub(crate) fn send<T, F>(&mut self, message: &str, check: F) -> Result<T, MapError>
    where
        F: FnOnce(CandidateState<'_>) -> Result<T, MapError>,
    {
        let (candidate, direct) = self.module.handler_entry(message)?;
        let root = self.root.as_mut_ptr() as i64;
        if let Some(entry) = candidate {
            return self.candidate(entry, root, check);
        }
        let saved_root = self.root.clone();
        let status = direct(root);
        let failure = self.host.borrow_mut().failure.take();
        let outcome = if let Some(failure) = failure {
            Err(failure)
        } else {
            Self::check(status).and_then(|()| check(self.state()))
        };
        if outcome.is_err() {
            self.root = saved_root;
        }
        outcome
    }

    pub(crate) fn dispatch_scene_event(
        &mut self,
        message: &str,
        args: &[SceneEventArg<'_>],
    ) -> Result<(), MapError> {
        if let Some(entry) = self.module.wave2_candidate(message)? {
            let root = self.root.as_mut_ptr() as i64;
            return w2::with_event_words(message, args, |words| {
                self.validate_candidate(
                    |context, validate| {
                        entry(
                            root,
                            words.as_ptr() as i64,
                            words.len() as i32,
                            context,
                            validate,
                        )
                    },
                    |_| Ok(()),
                )
            })
            .map_err(error)?;
        }
        self.send(message, |_| Ok(()))
    }

    fn candidate<T, F>(&mut self, entry: CandidateEntry, root: i64, check: F) -> Result<T, MapError>
    where
        F: FnOnce(CandidateState<'_>) -> Result<T, MapError>,
    {
        self.validate_candidate(|context, validate| entry(root, context, validate), check)
    }

    fn validate_candidate<T, F>(
        &mut self,
        call_entry: impl FnOnce(i64, i64) -> i32,
        check: F,
    ) -> Result<T, MapError>
    where
        F: FnOnce(CandidateState<'_>) -> Result<T, MapError>,
    {
        let previous = self.host.borrow().checkpoint();
        let mut call = CandidateCall {
            module: &self.module,
            host: &self.host,
            check: Some(check),
            result: None,
        };
        let status = call_entry(
            (&mut call as *mut CandidateCall<'_, F, T>) as i64,
            check_candidate::<F, T> as *const () as i64,
        );
        let mut host = self.host.borrow_mut();
        let failure = host.failure.take();
        let result = match (failure, call.result) {
            (Some(failure), _) | (None, Some(Err(failure))) => Err(failure),
            (None, result) => Self::check(status).and_then(|()| {
                result.ok_or_else(|| error("AC entry did not validate the candidate"))?
            }),
        };
        if result.is_err() {
            host.restore(previous);
        }
        result
    }

    pub(crate) fn map_files(&self, path: &str) -> Result<Arc<TileMapFiles>, MapError> {
        match self.host.borrow().admitted.get(path) {
            Some(ImportedAsset::Map(files)) => Ok(Arc::clone(files)),
            _ => Err(error(format!("AC package did not admit map {path:?}"))),
        }
    }

    pub(crate) fn reopen(
        &self,
        asset_root: &Path,
        description: &AgePackageDescription,
    ) -> Result<Self, MapError> {
        Self::open(Rc::clone(&self.module), asset_root, description)
    }

    pub(crate) fn same_scene_assets(&self, other: &Self) -> bool {
        let current = self.host.borrow();
        let next = other.host.borrow();
        current.admitted.len() == next.admitted.len()
            && current
                .admitted
                .iter()
                .all(|(path, asset)| match (asset, next.admitted.get(path)) {
                    (ImportedAsset::Scene(old), Some(ImportedAsset::Scene(new))) => {
                        old.identity == new.identity
                    }
                    _ => false,
                })
    }

    pub fn open_topdown(
        module: Rc<AcAssetModule>,
        asset_root: &Path,
        description: &AgePackageDescription,
    ) -> Result<Self, MapError> {
        Self::open(module, asset_root, description)
    }

    pub fn tick_with_graphics(&mut self, provider: Box<dyn AgeGfxHost>) -> Result<(), MapError> {
        let tick = self
            .module
            .tick
            .ok_or_else(|| error("AC module has no Life.Tick candidate entry"))?;
        let root = self.root.as_mut_ptr() as i64;
        self.host.borrow_mut().graphics = Some(provider);
        let result = self.candidate(tick, root, |_| Ok(()));
        self.host.borrow_mut().graphics = None;
        result
    }

    pub fn dispatch_message_with_graphics(
        &mut self,
        message: &str,
        provider: Option<Box<dyn AgeGfxHost>>,
    ) -> Result<(), MapError> {
        let (ordinal, entry) = self
            .module
            .receipt
            .entries
            .iter()
            .enumerate()
            .find(|(_, entry)| {
                entry.kind == AcmodEntryKind::Handler && entry.message.as_deref() == Some(message)
            })
            .ok_or_else(|| error(format!("unknown AC scene message {message:?}")))?;
        if entry.params != ["i64"] || entry.result != ["i32"] {
            return Err(error(format!(
                "unsupported AC scene message frame {message:?}"
            )));
        }
        let root = self.root.as_mut_ptr() as i64;
        self.host.borrow_mut().graphics = provider;
        let result = if let Some(symbol) = self.module.receipt.candidate_symbols[ordinal].as_deref()
        {
            let cand: CandidateEntry = unsafe { std::mem::transmute(self.module.address(symbol)?) };
            self.candidate(cand, root, |_| Ok(()))
        } else {
            let symbol = self.module.receipt.entry_symbols[ordinal].as_str();
            let direct: RootEntry = unsafe { std::mem::transmute(self.module.address(symbol)?) };
            let status = direct(root);
            if let Some(failure) = self.host.borrow_mut().failure.take() {
                Err(failure)
            } else {
                Self::check(status)
            }
        };
        self.host.borrow_mut().graphics = None;
        result
    }

    pub fn run_graphics_hook_i32(
        &mut self,
        provider: Option<Box<dyn AgeGfxHost>>,
    ) -> Result<i32, MapError> {
        let address = self
            .module
            .address(ace_native::acmod_state::GRAPHICS_HOOK_SYMBOL)?;
        let hook: extern "C" fn(i64, i64, i32) -> i32 = unsafe { std::mem::transmute(address) };
        let root = self.root.as_mut_ptr() as i64;
        self.host.borrow_mut().graphics = provider;
        let _guard = AcGraphicsGuard(&self.host);
        let mut out = 0i32;
        let status = hook(root, (&mut out as *mut i32) as i64, 4);
        if let Some(fault) = self.host.borrow_mut().failure.take() {
            return Err(fault);
        }
        if status != 4 {
            let name = ace_native::acmod_state::status_name(status).unwrap_or("invalid result");
            return Err(MapError::new(
                "topdown.gfx-hook",
                format!("{name} ({status})"),
            ));
        }
        Ok(out)
    }

    pub fn read_i32(&self, name: &str) -> Result<i32, String> {
        self.module.camera(self.root.as_ptr() as i64, name)
    }

    pub fn read_f32(&self, name: &str) -> Result<f32, String> {
        self.module.read_f32(self.root.as_ptr() as i64, name)
    }

    pub fn admitted_image(&self, path: &str) -> Option<Image2D> {
        match self.host.borrow().admitted.get(path) {
            Some(ImportedAsset::Image(image)) => Some(image.clone()),
            _ => None,
        }
    }

    pub fn table_abi(&self) -> Option<&str> {
        self.module.table_abi()
    }

    pub fn cell_names(&self) -> Vec<String> {
        self.module.cell_names()
    }

    pub fn module_sha256_str(&self) -> &str {
        self.module.module_sha256()
    }
}

impl Drop for AcAssetGuest {
    fn drop(&mut self) {
        (self.release)(self.root.as_mut_ptr() as i64);
    }
}
