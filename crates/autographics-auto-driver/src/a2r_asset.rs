//! PLAN-1103 / PLAN-1187: the AGE A2R asset & graphics host guest.
//!
//! Same products, same host services, different producer: the package event
//! program is lowered by `ace-a2x-rust` into a Rust cdylib (`a2r.mod/1`)
//! instead of machine code. The host keeps the resource admission, GPU and
//! scene machinery; the generated module owns init, resources, state,
//! handlers, graphics hook (`a2r.hook.v1`) and camera exports
//! (`a2r.camera.<name>.v1`).
//!
//! A2R state lives in per-DLL statics (no state-root buffer). Each guest
//! instance loads its own uniquely named DLL copy so multiple instances stay
//! isolated within the same process, and failed candidates / module updates
//! recover cleanly by reopening or rebuilding a fresh module copy.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use ace_av::age_gfx::AgeGfxHost;
use ace_av::age_package::project_scene_asset_rows;
use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::age_package::w2::{self, SceneEventArg};
use ace_core::source::age_package::{
    compile_age_package, compile_age_package_event_program_with_node, hierarchy_scene_read_name,
    AgePackageDescription, AgeSceneElement, AgeTileMapCamera, AgeViewExit,
};
use ace_core::source::age_resources::{
    CAP_AGE2D_INPUT, CAP_AGE2D_QUERY, CAP_AGE2D_SCENE, CAP_AGE2D_SPRITE,
};
use ace_core::source::packages::{
    PackageModuleInput, GENERATED_WORLD_CAPABILITY, PACKAGES_CAPABILITY,
};
use ace_native::acmod_host::{self as host};
use agp::render2d::tilemap::MapError;
use agp::render2d::tilemap_gpu::TileMapFiles;
use serde::{Deserialize, Serialize};

use crate::ac_asset::{asset_call, model_registry, AssetHost, AssetProfile, ImportedAsset};
use crate::authoring::assets;
use crate::authoring::gfx_host_port::Image2D;
use crate::authoring::scene_assets::SceneAsset;

const MODULE_ABI: &str = "a2r.mod/1";
const ASSET_MANIFEST_ABI: &str = "age.a2r.assets/1";

fn map_error(detail: impl Into<String>) -> MapError {
    MapError::new("age.a2r.asset", detail)
}

#[derive(Deserialize, Serialize)]
pub struct A2rReceipt {
    pub abi: String,
    pub module: A2rModuleIdentity,
    pub source_sha256: String,
    pub input_hash: String,
    pub entries: Vec<A2rEntry>,
    pub cells: Vec<A2rCell>,
    #[serde(default)]
    pub scene_reads: Vec<A2rSceneRead>,
    #[serde(default)]
    pub batch_reads: Vec<A2rBatchRead>,
    #[serde(default)]
    pub graphics_hook: Option<String>,
    #[serde(default)]
    pub cameras: Vec<A2rCamera>,
    pub units: Vec<A2rUnit>,
}

#[derive(Deserialize, Serialize)]
pub struct A2rModuleIdentity {
    pub file: String,
    pub sha256: String,
    pub producer: String,
}

#[derive(Deserialize, Serialize)]
pub struct A2rEntry {
    pub ordinal: u32,
    pub symbol: String,
    pub kind: String,
    pub msg: Option<String>,
    pub params: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub payload: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub result: Vec<String>,
}

#[derive(Deserialize, Serialize)]
pub struct A2rCell {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub width: u32,
    pub symbol: String,
}

#[derive(Deserialize, Serialize)]
pub struct A2rSceneRead {
    pub ordinal: u32,
    pub row: String,
    pub attr: String,
    pub axis: Option<u32>,
    pub kind: String,
    pub symbol: String,
}

#[derive(Deserialize, Serialize)]
pub struct A2rBatchRead {
    pub ordinal: u32,
    pub row: String,
    pub attr: String,
    pub width: u32,
    pub symbol: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq)]
pub struct A2rCamera {
    pub name: String,
    pub symbol: String,
}

#[derive(Deserialize, Serialize)]
pub struct A2rUnit {
    pub key: String,
    pub sha256: String,
}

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
    hook: Option<String>,
    cameras: Vec<String>,
    entry_node: Option<String>,
}

struct RevisionOutput {
    path: PathBuf,
    files: Vec<PathBuf>,
}

impl RevisionOutput {
    fn new(parent: &Path) -> Result<Self, MapError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = parent.join(format!(
                "a2r-revision-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, files: Vec::new() }),
                Err(failure) if failure.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(failure) => return Err(map_error(failure.to_string())),
            }
        }
    }
}

impl Drop for RevisionOutput {
    fn drop(&mut self) {
        for file in &self.files {
            let _ = std::fs::remove_file(file);
        }
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub struct A2rAssetModule {
    pub sources: Vec<(String, String)>,
    pub entry: String,
    pub profile: AssetProfile,
    pub receipt: A2rReceipt,
    pub description: AgePackageDescription,
    directory: PathBuf,
    compiler: Option<BuildContext>,
    frozen_assets: Option<AssetManifest>,
    wrote_assets: Cell<bool>,
    _revision: Option<RevisionOutput>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn validate_wave2_receipt(
    receipt: &A2rReceipt,
    sources: &[(String, String)],
    entry: &str,
) -> Result<(), String> {
    let source = sources.iter().find(|(id, _)| id == entry);
    if receipt.module.file != format!("{}.a2rmod.dll", entry_stem(entry))
        || receipt.module.producer != "ace-a2x-rust"
        || source.is_none_or(|(_, src)| sha256_hex(src.as_bytes()) != receipt.source_sha256)
        || receipt.units.len() != sources.len()
        || receipt
            .units
            .iter()
            .map(|unit| &unit.key)
            .collect::<BTreeSet<_>>()
            .len()
            != sources.len()
    {
        return Err("a2r.module.mismatch: invalid Wave 2 source or module identity".into());
    }
    for (ordinal, entry) in receipt.entries.iter().enumerate() {
        let packed =
            entry.msg.as_deref().is_some_and(w2::is_scene_event) && !entry.payload.is_empty();
        let expected = match entry.kind.as_str() {
            "init" => "a2r.init.v1".into(),
            "seed" => "a2r.seed.v1".into(),
            "handler" if packed => format!("a2r.w2.call.{ordinal}.v1"),
            "handler" => format!("a2r.call.{ordinal}.v1"),
            "text" => format!("a2r.text.{ordinal}.v1"),
            _ => {
                return Err(format!(
                    "a2r.module.mismatch: invalid Wave 2 entry kind {ordinal}"
                ))
            }
        };
        if entry.ordinal as usize != ordinal
            || entry.symbol != expected
            || (entry.kind == "handler" && entry.result != ["i32"])
            || (packed
                && (entry.params != ["i64", "i32"]
                    || !entry
                        .msg
                        .as_deref()
                        .is_some_and(|msg| w2::matches_event_payload(msg, &entry.payload))))
        {
            return Err(format!(
                "a2r.module.mismatch: invalid Wave 2 frame {ordinal}"
            ));
        }
    }
    Ok(())
}

fn validate_wave2_reads(
    receipt: &A2rReceipt,
    program: &ace_core::source::age_component::ComponentEventProgram,
) -> Result<(), String> {
    use ace_core::source::ast::TypeWord;
    if receipt.scene_reads.len() != program.scene_values.len()
        || receipt.batch_reads.len() != program.batch_values.len()
    {
        return Err("a2r.module.mismatch: Wave 2 projection table length differs".into());
    }
    for (index, (actual, expected)) in receipt.scene_reads.iter().zip(&program.scene_values).enumerate() {
        let kind = match expected.ty {
            TypeWord::Int | TypeWord::I32 => "i32",
            TypeWord::Float => "f32",
            TypeWord::Bool => "bool",
            TypeWord::Str | TypeWord::StrOwned => "str",
            _ => return Err(format!("a2r.module.mismatch: unsupported Wave 2 scene read {index}")),
        };
        if actual.ordinal as usize != index
            || actual.row != expected.row
            || actual.attr != expected.attr
            || actual.axis.map(|axis| axis as usize) != expected.axis
            || actual.kind != kind
            || actual.symbol != format!("a2r.scene.{index}.v1")
        {
            return Err(format!("a2r.module.mismatch: invalid Wave 2 scene read {index}"));
        }
    }
    for (index, (actual, expected)) in receipt.batch_reads.iter().zip(&program.batch_values).enumerate() {
        if actual.ordinal as usize != index
            || actual.row != expected.row
            || actual.attr != expected.attr
            || actual.width as usize != expected.width
            || actual.symbol != format!("a2r.batch.{index}.v1")
        {
            return Err(format!("a2r.module.mismatch: invalid Wave 2 batch read {index}"));
        }
    }
    Ok(())
}

fn caps_for(profile: AssetProfile, has_hook: bool) -> Vec<String> {
    let mut caps: Vec<String> = [PACKAGES_CAPABILITY, "ac.runtime.text.v1"]
        .into_iter()
        .chain(profile.capabilities().iter().copied())
        .map(str::to_owned)
        .collect();
    if has_hook && !matches!(profile, AssetProfile::Topdown) {
        caps.extend(
            [
                CAP_AGE2D_QUERY,
                CAP_AGE2D_INPUT,
                CAP_AGE2D_SCENE,
                CAP_AGE2D_SPRITE,
            ]
            .map(str::to_owned),
        );
    }
    caps.push(GENERATED_WORLD_CAPABILITY.to_string());
    caps
}

fn description_cameras(description: &AgePackageDescription) -> Vec<String> {
    let mut names = Vec::new();
    let mut seen = BTreeSet::new();
    for component in &description.components {
        if component.module != description.entry {
            continue;
        }
        for row in &component.scene {
            if let AgeSceneElement::TileMap(tilemap) = &row.element {
                if let AgeTileMapCamera::ModelField(field) = &tilemap.camera_x {
                    if seen.insert(field.clone()) {
                        names.push(field.clone());
                    }
                }
            }
        }
    }
    names
}

fn entry_stem(entry: &str) -> String {
    entry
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

fn module_program(
    units: &[PackageModuleInput],
    entry: &str,
    entry_node: Option<&str>,
    profile: AssetProfile,
    has_hook: bool,
) -> Result<
    (
        ace_core::source::age_component::ComponentEventProgram,
        String,
    ),
    String,
> {
    let caps = caps_for(profile, has_hook);
    let mut checked = compile_age_package_event_program_with_node(
        units,
        &format!("app::{entry}"),
        LegacyWidgetAlias::Reject,
        &caps,
        None,
        true,
        entry_node,
    )
    .map_err(|diagnostics| format!("{diagnostics:?}"))?;
    let mut plan = checked
        .checked
        .module_globals()
        .cloned()
        .unwrap_or_default();
    for (index, symbol) in checked.cell_names.iter().enumerate() {
        if !plan.facts.iter().any(|fact| &fact.symbol == symbol) {
            plan.facts.push(ace_core::verify::GlobalFact {
                symbol: symbol.clone(),
                name: checked
                    .fields
                    .get(index)
                    .map(|field| field.0.clone())
                    .unwrap_or_else(|| symbol.clone()),
                mutable: true,
            });
        }
    }
    checked.checked.set_module_globals(plan);
    let input_hash = checked.input_hash.clone();
    Ok((
        ace_core::source::age_component::ComponentEventProgram {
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
        },
        input_hash,
    ))
}

fn asset_identity_of(asset: &ImportedAsset) -> AssetIdentity {
    match asset {
        ImportedAsset::Map(files) => AssetIdentity {
            sha256: files
                .asset
                .sha256()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
            byte_length: files.asset.byte_length(),
        },
        ImportedAsset::Image(image) => AssetIdentity {
            sha256: image.sha256.clone(),
            byte_length: image.byte_length as usize,
        },
        ImportedAsset::Scene(asset) => AssetIdentity {
            sha256: asset.identity.closure_sha256.clone(),
            byte_length: asset.identity.byte_length,
        },
        ImportedAsset::Model(asset) => AssetIdentity {
            sha256: asset.identity.sha256.clone(),
            byte_length: asset.identity.byte_length,
        },
    }
}

impl A2rAssetModule {
    pub fn build(
        sources: Vec<(String, String)>,
        entry: &str,
        output: &Path,
        profile: AssetProfile,
    ) -> Result<Rc<Self>, String> {
        Self::build_with_exports(sources, entry, output, profile, None, &[])
    }

    pub fn build_with_hook(
        sources: Vec<(String, String)>,
        entry: &str,
        output: &Path,
        profile: AssetProfile,
        hook: Option<&str>,
    ) -> Result<Rc<Self>, String> {
        Self::build_with_exports(sources, entry, output, profile, hook, &[])
    }

    pub fn build_with_exports(
        sources: Vec<(String, String)>,
        entry: &str,
        output: &Path,
        profile: AssetProfile,
        hook: Option<&str>,
        cameras: &[&str],
    ) -> Result<Rc<Self>, String> {
        Self::build_with_node_and_exports(sources, entry, None, output, profile, hook, cameras)
    }

    /// PLAN-1193: build a Topdown2D A2R module (`a2r.mod/1`) with an optional
    /// explicit root component (`entry_node`, e.g. `Some("Player")` / `Some("Target")`)
    /// and optional graphics hook (`load_atlas`, `load_missing`, `peek`, ...).
    pub fn build_topdown(
        sources: Vec<(String, String)>,
        entry: &str,
        entry_node: Option<&str>,
        output: &Path,
        hook: Option<&str>,
    ) -> Result<Rc<Self>, String> {
        Self::build_with_node_and_exports(
            sources,
            entry,
            entry_node,
            output,
            AssetProfile::Topdown,
            hook,
            &[],
        )
    }

    pub fn load_topdown(
        sources: Vec<(String, String)>,
        entry: &str,
        directory: &Path,
    ) -> Result<Rc<Self>, String> {
        Self::load(sources, entry, directory, AssetProfile::Topdown)
    }

    pub fn build_with_node_and_exports(
        sources: Vec<(String, String)>,
        entry: &str,
        entry_node: Option<&str>,
        output: &Path,
        profile: AssetProfile,
        hook: Option<&str>,
        cameras: &[&str],
    ) -> Result<Rc<Self>, String> {
        std::fs::create_dir_all(output).map_err(|e| e.to_string())?;
        let output = output.canonicalize().map_err(|e| e.to_string())?;
        let compiler = BuildContext {
            output_root: output,
            hook: hook.map(str::to_owned),
            cameras: cameras.iter().map(|c| (*c).to_owned()).collect(),
            entry_node: entry_node.map(str::to_owned),
        };
        Self::build_revision(sources, entry, compiler, profile, None)
    }

    fn build_revision(
        sources: Vec<(String, String)>,
        entry: &str,
        compiler: BuildContext,
        profile: AssetProfile,
        mut revision: Option<RevisionOutput>,
    ) -> Result<Rc<Self>, String> {
        let output = revision
            .as_ref()
            .map_or(&compiler.output_root, |rev| &rev.path)
            .clone();
        let has_hook = compiler.hook.is_some();
        let units: Vec<PackageModuleInput> = sources
            .iter()
            .map(|(id, source)| PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: id.clone(),
                source: source.clone(),
                provider: None,
            })
            .collect();
        let description = compile_age_package(
            &units,
            &format!("app::{entry}"),
            LegacyWidgetAlias::Reject,
            &caps_for(profile, has_hook),
        )
        .map_err(|diagnostics| format!("a2r asset package: {diagnostics:?}"))?
        .description;
        let (program, input_hash) = module_program(
            &units,
            entry,
            compiler.entry_node.as_deref(),
            profile,
            has_hook,
        )
        .map_err(|diagnostics| format!("a2r asset event program: {diagnostics:?}"))?;
        let source_sha = sources
            .iter()
            .find(|(id, _)| id == entry)
            .map(|(_, source)| sha256_hex(source.as_bytes()))
            .unwrap_or_default();
        let camera_owned: Vec<String> = if !compiler.cameras.is_empty() {
            compiler.cameras.clone()
        } else if matches!(profile, AssetProfile::Map) {
            description_cameras(&description)
        } else {
            Vec::new()
        };
        let camera_refs: Vec<&str> = camera_owned.iter().map(String::as_str).collect();
        let assembled = if profile == AssetProfile::Wave2 {
            ace_a2x_rust::assemble_wave2_event_program_module(&program, &source_sha, &input_hash)
        } else {
            ace_a2x_rust::assemble_event_program_module_with_exports(
                &program,
                &source_sha,
                &input_hash,
                compiler.hook.as_deref(),
                &camera_refs,
            )
        }
        .map_err(|reject| format!("a2r module: {reject:?}"))?;
        let stem = entry_stem(entry);
        let rs_path = output.join(format!("{stem}.a2rmod.rs"));
        std::fs::write(&rs_path, &assembled.lib_rs).map_err(|e| e.to_string())?;
        let dll_path = output.join(format!("{stem}.a2rmod.dll"));
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let crate_name = format!("a2r_age_{stem}");
        let compiled = std::process::Command::new(rustc)
            .args([
                "--edition",
                "2021",
                "--crate-name",
                &crate_name,
                "--crate-type",
                "cdylib",
                "-o",
            ])
            .arg(&dll_path)
            .arg(&rs_path)
            .current_dir(&output)
            .output()
            .map_err(|e| format!("a2r module: spawn rustc: {e}"))?;
        if !compiled.status.success() {
            return Err(format!(
                "a2r module: rustc failed:\n{}",
                String::from_utf8_lossy(&compiled.stderr)
            ));
        }
        let bytes = std::fs::read(&dll_path).map_err(|e| e.to_string())?;
        let receipt = A2rReceipt {
            abi: MODULE_ABI.to_string(),
            module: A2rModuleIdentity {
                file: format!("{stem}.a2rmod.dll"),
                sha256: sha256_hex(&bytes),
                producer: "ace-a2x-rust".to_string(),
            },
            source_sha256: source_sha,
            input_hash,
            entries: assembled
                .entries
                .iter()
                .map(|e| A2rEntry {
                    ordinal: e.ordinal,
                    symbol: e.symbol.clone(),
                    kind: e.kind.as_str().to_string(),
                    msg: e.msg.clone(),
                    params: e.params.clone(),
                    result: if profile == AssetProfile::Wave2 {
                        e.result.clone()
                    } else {
                        Vec::new()
                    },
                    payload: if profile == AssetProfile::Wave2 {
                        e.payload.clone()
                    } else {
                        Vec::new()
                    },
                })
                .collect(),
            cells: assembled
                .cells
                .iter()
                .map(|c| A2rCell {
                    name: c.name.clone(),
                    ty: c.spelling.clone(),
                    width: c.width,
                    symbol: c.symbol.clone(),
                })
                .collect(),
            scene_reads: assembled
                .scene_reads
                .iter()
                .map(|r| A2rSceneRead {
                    ordinal: r.ordinal,
                    row: r.row.clone(),
                    attr: r.attr.clone(),
                    axis: r.axis,
                    kind: r.kind.to_string(),
                    symbol: r.symbol.clone(),
                })
                .collect(),
            batch_reads: assembled
                .batch_reads
                .iter()
                .map(|r| A2rBatchRead {
                    ordinal: r.ordinal,
                    row: r.row.clone(),
                    attr: r.attr.clone(),
                    width: r.width,
                    symbol: r.symbol.clone(),
                })
                .collect(),
            graphics_hook: assembled.graphics_hook.clone(),
            cameras: assembled
                .cameras
                .iter()
                .map(|c| A2rCamera {
                    name: c.name.clone(),
                    symbol: c.symbol.clone(),
                })
                .collect(),
            units: sources
                .iter()
                .map(|(id, source)| A2rUnit {
                    key: format!("app::{id}"),
                    sha256: sha256_hex(source.as_bytes()),
                })
                .collect(),
        };
        let receipt_path = output.join(format!("{stem}.a2rmod.json"));
        std::fs::write(
            &receipt_path,
            serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        if let Some(rev) = &mut revision {
            rev.files.extend([rs_path, dll_path, receipt_path]);
        }
        Ok(Rc::new(Self {
            sources,
            entry: entry.to_string(),
            profile,
            receipt,
            description,
            directory: output,
            compiler: Some(compiler),
            frozen_assets: None,
            wrote_assets: Cell::new(false),
            _revision: revision,
        }))
    }

    pub fn load(
        sources: Vec<(String, String)>,
        entry: &str,
        directory: &Path,
        profile: AssetProfile,
    ) -> Result<Rc<Self>, String> {
        let directory = directory.canonicalize().map_err(|e| e.to_string())?;
        let stem = entry_stem(entry);
        let text = std::fs::read_to_string(directory.join(format!("{stem}.a2rmod.json")))
            .map_err(|e| e.to_string())?;
        let receipt: A2rReceipt = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if receipt.abi != MODULE_ABI {
            return Err(format!("a2r.module.mismatch: abi `{}`", receipt.abi));
        }
        if profile == AssetProfile::Wave2 {
            validate_wave2_receipt(&receipt, &sources, entry)?;
        }
        let bytes =
            std::fs::read(directory.join(&receipt.module.file)).map_err(|e| e.to_string())?;
        if sha256_hex(&bytes) != receipt.module.sha256 {
            return Err("a2r.module.mismatch: module bytes differ".into());
        }
        let mut seen_batches = BTreeSet::new();
        for (index, read) in receipt.batch_reads.iter().enumerate() {
            let expected_symbol = format!("a2r.batch.{index}.v1");
            if read.ordinal as usize != index
                || read.row.is_empty()
                || read.attr.is_empty()
                || (read.width != 3 && read.width != 16)
                || read.symbol != expected_symbol
                || !seen_batches.insert((read.row.as_str(), read.attr.as_str()))
            {
                return Err(format!(
                    "a2r.module.mismatch: invalid or repeated batch read {index}"
                ));
            }
        }
        for unit in &receipt.units {
            let source = sources
                .iter()
                .find(|(id, _)| format!("app::{id}") == unit.key)
                .ok_or_else(|| format!("a2r.module.mismatch: unit `{}`", unit.key))?;
            if sha256_hex(source.1.as_bytes()) != unit.sha256 {
                return Err(format!(
                    "a2r.module.mismatch: unit `{}` was built from another source",
                    unit.key
                ));
            }
        }
        let manifest_path = directory.join(format!("{stem}.a2r-assets.json"));
        let frozen_assets = if manifest_path.exists() {
            let raw = std::fs::read(&manifest_path).map_err(|e| e.to_string())?;
            let manifest: AssetManifest = serde_json::from_slice(&raw)
                .map_err(|e| format!("invalid A2R asset manifest: {e}"))?;
            if manifest.abi != ASSET_MANIFEST_ABI
                || manifest.module_sha256 != receipt.module.sha256
            {
                return Err("a2r.module.mismatch: prebuilt A2R asset manifest does not match the module".into());
            }
            Some(manifest)
        } else if profile == AssetProfile::Wave2 {
            return Err("a2r.module.mismatch: missing Wave 2 asset manifest".into());
        } else {
            None
        };
        let has_hook = receipt.graphics_hook.is_some();
        let units: Vec<PackageModuleInput> = sources
            .iter()
            .map(|(id, source)| PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: id.clone(),
                source: source.clone(),
                provider: None,
            })
            .collect();
        let description = compile_age_package(
            &units,
            &format!("app::{entry}"),
            LegacyWidgetAlias::Reject,
            &caps_for(profile, has_hook),
        )
        .map_err(|diagnostics| format!("a2r asset package: {diagnostics:?}"))?
        .description;
        if profile == AssetProfile::Wave2 {
            let view = description
                .components
                .iter()
                .find(|component| {
                    component.module == description.entry
                        && component.exits.contains(&AgeViewExit::View3d)
                })
                .ok_or("a2r.module.mismatch: missing Wave 2 root")?;
            let (program, input_hash) =
                module_program(&units, entry, Some(&view.name), profile, false)?;
            validate_wave2_reads(&receipt, &program)?;
            let frames = receipt
                .entries
                .iter()
                .filter(|entry| entry.kind == "handler");
            if receipt.input_hash != input_hash
                || frames.clone().count() != program.handlers.len()
                || !frames.zip(program.handlers).all(|(frame, handler)| {
                    frame.msg.as_deref() == Some(&handler.msg)
                        && if w2::is_scene_event(&handler.msg) && !handler.payload.is_empty() {
                            w2::matches_event_payload(&handler.msg, &handler.payload)
                                && w2::matches_event_payload(&handler.msg, &frame.payload)
                        } else {
                            handler.payload.is_empty() == frame.payload.is_empty()
                                && (!handler.payload.is_empty() || frame.params.is_empty())
                        }
                })
            {
                return Err(
                    "a2r.module.mismatch: Wave 2 handler layout differs from checked source".into(),
                );
            }
        }
        Ok(Rc::new(Self {
            sources,
            entry: entry.to_string(),
            profile,
            receipt,
            description,
            directory,
            compiler: None,
            frozen_assets,
            wrote_assets: Cell::new(false),
            _revision: None,
        }))
    }

    pub fn module_sha256(&self) -> &str {
        &self.receipt.module.sha256
    }

    pub fn graphics_hook(&self) -> Option<&str> {
        self.receipt.graphics_hook.as_deref()
    }

    pub fn cameras(&self) -> &[A2rCamera] {
        &self.receipt.cameras
    }

    fn bind_asset_identities(&self, host: &AssetHost) -> Result<(), String> {
        if self.frozen_assets.is_none() && (self._revision.is_some() || self.wrote_assets.get()) {
            return Ok(());
        }
        let assets: BTreeMap<_, _> = host
            .admitted
            .iter()
            .map(|(path, asset)| (path.clone(), asset_identity_of(asset)))
            .collect();
        if let Some(frozen) = &self.frozen_assets {
            if assets != frozen.assets {
                return Err("prebuilt A2R asset closure differs from the manifest".into());
            }
        } else if let Some(compiler) = &self.compiler {
            let stem = entry_stem(&self.entry);
            let path = compiler.output_root.join(format!("{stem}.a2r-assets.json"));
            let manifest = AssetManifest {
                abi: ASSET_MANIFEST_ABI.to_owned(),
                module_sha256: self.receipt.module.sha256.clone(),
                assets,
            };
            let contents = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
            let staged = path.with_extension(format!("{}.tmp", std::process::id()));
            std::fs::write(&staged, contents).map_err(|e| e.to_string())?;
            let published = std::fs::rename(&staged, &path);
            if published.is_err() {
                let _ = std::fs::remove_file(&staged);
            }
            published.map_err(|e| e.to_string())?;
            self.wrote_assets.set(true);
        }
        Ok(())
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct A2rHostArg {
    kind: u32,
    a: u64,
    b: u64,
}

/// Must stay layout-identical with `A2rHostFrame` in `ace-a2x-rust::rt`.
#[repr(C)]
#[derive(Clone, Copy)]
struct A2rHostFrame {
    argc: u32,
    status: i32,
    args: [A2rHostArg; 8],
    out: A2rHostArg,
    results: [u32; 32],
    result_count: u32,
}

#[repr(C)]
struct A2rHostTable {
    abi: u32,
    count: u32,
    ctx: i64,
    call: Option<unsafe extern "system" fn(i64, u32, u32, *mut A2rHostFrame) -> i32>,
    resolve: Option<unsafe extern "system" fn(*const u8, i32) -> i32>,
}

unsafe extern "system" fn a2r_call(
    context: i64,
    service: u32,
    sequence: u32,
    frame: *mut A2rHostFrame,
) -> i32 {
    if frame.is_null() {
        return host::ST_FRAME;
    }
    let frame = unsafe { &mut *frame };
    if host::SERVICES
        .get(service as usize)
        .is_some_and(|spec| spec.shape == host::Shape::Graphics)
    {
        if frame.argc as usize > host::GRAPHICS_MAX_ARGS {
            return host::ST_FRAME;
        }
        let mut gfx = host::GraphicsFrame {
            argc: frame.argc,
            result_count: 0,
            args: [host::HostArg::default(); host::GRAPHICS_MAX_ARGS],
            results: [0; host::GRAPHICS_MAX_RESULTS],
        };
        for (target, source) in gfx.args.iter_mut().zip(frame.args.iter()) {
            *target = host::HostArg {
                kind: source.kind,
                a: source.a,
                b: source.b,
            };
        }
        let status = asset_call(
            context,
            service,
            sequence,
            (&mut gfx as *mut host::GraphicsFrame).cast(),
        );
        frame.status = status;
        let count = (gfx.result_count as usize).min(host::GRAPHICS_MAX_RESULTS);
        frame.result_count = count as u32;
        frame.results[..count].copy_from_slice(&gfx.results[..count]);
        return status;
    }
    if host::SERVICES
        .get(service as usize)
        .is_some_and(|spec| spec.shape == host::Shape::Image2DIdentity)
    {
        let mut iframe = host::Image2DFrame {
            argc: frame.argc,
            status: frame.status,
            args: [host::HostArg::default(); 4],
            out: host::HostArg::default(),
            width: 0,
            height: 0,
        };
        for (target, source) in iframe.args.iter_mut().zip(frame.args.iter()) {
            *target = host::HostArg {
                kind: source.kind,
                a: source.a,
                b: source.b,
            };
        }
        let status = asset_call(
            context,
            service,
            sequence,
            (&mut iframe as *mut host::Image2DFrame).cast(),
        );
        frame.status = status;
        frame.out = A2rHostArg {
            kind: iframe.out.kind,
            a: iframe.out.a,
            b: iframe.out.b,
        };
        frame.results[0] = iframe.width;
        frame.results[1] = iframe.height;
        frame.result_count = if status == 0 { 2 } else { 0 };
        return status;
    }
    let mut host_frame = host::HostFrame {
        argc: frame.argc,
        status: frame.status,
        args: [host::HostArg::default(); 4],
        out: host::HostArg::default(),
    };
    for (target, source) in host_frame.args.iter_mut().zip(frame.args.iter()) {
        *target = host::HostArg {
            kind: source.kind,
            a: source.a,
            b: source.b,
        };
    }
    let status = asset_call(context, service, sequence, &mut host_frame);
    frame.status = host_frame.status;
    frame.out = A2rHostArg {
        kind: host_frame.out.kind,
        a: host_frame.out.a,
        b: host_frame.out.b,
    };
    status
}

unsafe extern "system" fn a2r_resolve(name: *const u8, len: i32) -> i32 {
    if name.is_null() || len < 0 {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(name, len as usize) };
    let Ok(symbol) = std::str::from_utf8(bytes) else {
        return -1;
    };
    host::service_id(symbol).map(|id| id as i32).unwrap_or(-1)
}

type InitEntry = extern "C" fn() -> i32;
type BindEntry = extern "C" fn(i64, i64) -> i32;
type HandlerEntry = extern "C" fn() -> i32;
type SceneScalar = extern "C" fn() -> i64;
type SceneText = extern "C" fn(*mut u8, i32) -> i32;
type CellEntry = extern "C" fn() -> i64;

pub struct A2rAssetGuest {
    module: Rc<A2rAssetModule>,
    copy: PathBuf,
    library: Option<libloading::Library>,
    host: Rc<RefCell<AssetHost>>,
    table: Box<A2rHostTable>,
    init: InitEntry,
    bind: BindEntry,
    hook: Option<extern "C" fn() -> i32>,
    hook_result: Option<extern "C" fn(*mut u8, i32) -> i32>,
    checkpoint: Option<CheckpointEntries>,
}

#[derive(Clone, Copy)]
struct CheckpointEntries {
    capture: extern "C" fn() -> *mut c_void,
    finish: extern "C" fn(*mut c_void, i32),
    release: extern "C" fn(),
}

struct A2rCheckpoint {
    state: *mut c_void,
    finish: extern "C" fn(*mut c_void, i32),
    commit: bool,
}

impl Drop for A2rCheckpoint {
    fn drop(&mut self) {
        (self.finish)(self.state, i32::from(self.commit));
    }
}

struct CopyCleanup(Option<PathBuf>);
impl Drop for CopyCleanup {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

struct A2rGraphicsGuard(Rc<RefCell<AssetHost>>);
impl Drop for A2rGraphicsGuard {
    fn drop(&mut self) {
        self.0.borrow_mut().graphics = None;
    }
}

impl A2rAssetGuest {
    pub fn open(module: Rc<A2rAssetModule>, asset_root: &Path) -> Result<Self, String> {
        static NEXT_COPY: AtomicU64 = AtomicU64::new(0);
        let stem = module
            .receipt
            .module
            .file
            .strip_suffix(".a2rmod.dll")
            .ok_or("a2r module: bad file name")?;
        let mut origins = BTreeMap::new();
        for resource in &module.description.resources {
            if module.profile.admits_resource(&resource.op) {
                if let (Some(path), Some(span)) = (&resource.symbol, resource.path_span) {
                    origins.insert(
                        path.clone(),
                        format!("{} @{}..{}", resource.module, span.start, span.end),
                    );
                }
            }
        }
        let mut animated_paths = BTreeSet::new();
        if module.profile == AssetProfile::Wave2 {
            animated_paths = crate::ac_asset::wave2_deform_paths(&module.description)
                .map_err(|error| error.to_string())?;
        } else if matches!(module.profile, AssetProfile::Clips) {
            if let Some((index, component)) =
                module
                    .description
                    .components
                    .iter()
                    .enumerate()
                    .find(|(_, component)| {
                        component.module == module.description.entry
                            && component.exits.contains(&AgeViewExit::View3d)
                    })
            {
                for row in project_scene_asset_rows(&module.description, index)? {
                    if component.scene.iter().any(|element| {
                        element.name == row.name
                            && matches!(&element.element, AgeSceneElement::SceneAsset(projection) if projection.has_clip)
                    }) {
                        animated_paths.insert(row.path);
                    }
                }
            }
        }
        let host = Rc::new(RefCell::new(AssetHost {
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
        let table = Box::new(A2rHostTable {
            abi: host::INSTANCE_DISPATCH_TABLE_ABI,
            count: host::SERVICES.len() as u32,
            ctx: context,
            call: Some(a2r_call),
            resolve: Some(a2r_resolve),
        });
        let source = module.directory.join(&module.receipt.module.file);
        let copy_id = NEXT_COPY.fetch_add(1, Ordering::Relaxed);
        let copy = module.directory.join(format!(
            "{stem}.{}.{copy_id}.a2rmod.dll",
            std::process::id()
        ));
        std::fs::copy(&source, &copy).map_err(|e| e.to_string())?;
        let mut copy_guard = CopyCleanup(Some(copy.clone()));
        if module.profile == AssetProfile::Wave2 {
            let bytes = std::fs::read(&copy).map_err(|error| error.to_string())?;
            if sha256_hex(&bytes) != module.receipt.module.sha256 {
                return Err("a2r.module.mismatch: Wave 2 module changed before loading".into());
            }
        }
        let library = Some(
            unsafe { libloading::Library::new(&copy) }
                .map_err(|e| format!("a2r module: load {}: {e}", copy.display()))?,
        );
        let init: InitEntry = unsafe {
            *library
                .as_ref()
                .unwrap()
                .get(b"a2r.init.v1")
                .map_err(|e| format!("a2r module: init: {e}"))?
        };
        let bind: BindEntry = unsafe {
            *library
                .as_ref()
                .unwrap()
                .get(b"acmod.host.bind.v1")
                .map_err(|e| format!("a2r module: bind: {e}"))?
        };
        let checkpoint = if module.profile == AssetProfile::Wave2 {
            use ace_a2x_rust::module::{CHECKPOINT_SYMBOL, FINISH_SYMBOL, RELEASE_SYMBOL};
            let library = library.as_ref().unwrap();
            // These names and frames are fixed by the Wave 2 producer.
            Some(unsafe {
                CheckpointEntries {
                    capture: *library.get(CHECKPOINT_SYMBOL.as_bytes())
                        .map_err(|e| format!("a2r.wave2.checkpoint: capture export: {e}"))?,
                    finish: *library.get(FINISH_SYMBOL.as_bytes())
                        .map_err(|e| format!("a2r.wave2.checkpoint: finish export: {e}"))?,
                    release: *library.get(RELEASE_SYMBOL.as_bytes())
                        .map_err(|e| format!("a2r.wave2.checkpoint: release export: {e}"))?,
                }
            })
        } else {
            None
        };
        let hook: Option<extern "C" fn() -> i32> = unsafe {
            library
                .as_ref()
                .unwrap()
                .get::<extern "C" fn() -> i32>(b"a2r.hook.v1")
                .ok()
                .map(|symbol| *symbol)
        };
        let hook_result: Option<extern "C" fn(*mut u8, i32) -> i32> = unsafe {
            library
                .as_ref()
                .unwrap()
                .get::<extern "C" fn(*mut u8, i32) -> i32>(b"a2r.hook.result.v1")
                .ok()
                .map(|symbol| *symbol)
        };
        copy_guard.0.take();
        let guest = Self {
            module,
            copy,
            library,
            host,
            table,
            init,
            bind,
            hook,
            hook_result,
            checkpoint,
        };
        let root = 0i64;
        let status = (guest.bind)(root, (&*guest.table as *const A2rHostTable) as i64);
        if status != 0 {
            return Err(format!("a2r module: bind status {status}"));
        }
        let status = (guest.init)();
        if status != 0 {
            if let Some(failure) = guest.host.borrow_mut().failure.take() {
                return Err(failure.to_string());
            }
            return Err(format!("a2r module: init status {status}"));
        }
        guest.module.bind_asset_identities(&guest.host.borrow())?;
        Ok(guest)
    }

    pub(crate) fn with_wave2_checkpoint<T>(
        &mut self,
        operation: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let entries = self.checkpoint.ok_or("a2r.wave2.checkpoint: missing exports")?;
        let state = (entries.capture)();
        if state.is_null() {
            return Err("a2r.wave2.checkpoint: could not capture module state".into());
        }
        let mut previous = A2rCheckpoint {
            state,
            finish: entries.finish,
            commit: false,
        };
        let assets = self.host.borrow().checkpoint();
        let result = operation(self);
        if result.is_err() {
            self.host.borrow_mut().restore(assets);
        } else {
            previous.commit = true;
        }
        result
    }

    pub fn reopen(&self, asset_root: &Path) -> Result<Self, String> {
        Self::open(Rc::clone(&self.module), asset_root)
    }

    pub fn graphics_hook(&self) -> Option<&str> {
        self.module.graphics_hook()
    }

    pub fn camera(&self, name: &str) -> Result<i32, String> {
        let library = self.library.as_ref().ok_or("a2r guest is closed")?;
        if let Some(cam) = self.module.receipt.cameras.iter().find(|c| c.name == name) {
            let getter: CellEntry = unsafe {
                *library
                    .get(cam.symbol.as_bytes())
                    .map_err(|e| format!("A2R camera `{name}` symbol {}: {e}", cam.symbol))?
            };
            return Ok(getter() as i32);
        }
        let direct = format!("a2r.camera.{name}.v1");
        if let Ok(symbol) = unsafe { library.get::<CellEntry>(direct.as_bytes()) } {
            let getter: CellEntry = *symbol;
            return Ok(getter() as i32);
        }
        let cell = self
            .module
            .receipt
            .cells
            .iter()
            .find(|cell| {
                cell.name == name
                    && cell.width == 4
                    && matches!(cell.ty.as_str(), "int" | "i32")
            })
            .ok_or_else(|| format!("missing A2R integer camera field {name:?}"))?;
        let getter: CellEntry = unsafe {
            *library
                .get(cell.symbol.as_bytes())
                .map_err(|e| format!("A2R camera `{name}` cell {}: {e}", cell.symbol))?
        };
        Ok(getter() as i32)
    }

    pub fn map_files(&self, path: &str) -> Result<Arc<TileMapFiles>, MapError> {
        match self.host.borrow().admitted.get(path) {
            Some(ImportedAsset::Map(files)) => Ok(Arc::clone(files)),
            _ => Err(map_error(format!("A2R package did not admit map {path:?}"))),
        }
    }

    pub fn scene_files(&self, path: &str, animated: bool) -> Result<Arc<SceneAsset>, String> {
        match self.host.borrow().admitted.get(path) {
            Some(ImportedAsset::Scene(files)) if files.animation.is_some() == animated => {
                Ok(Arc::clone(files))
            }
            Some(ImportedAsset::Scene(_)) => {
                Err("unsupported: animations require explicit node animation profile".into())
            }
            _ => Err(format!("A2R package did not admit scene {path:?}")),
        }
    }

    pub fn same_scene_assets(&self, other: &Self) -> bool {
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

    pub fn call_hook(&mut self) -> Result<(), String> {
        let hook = self
            .hook
            .ok_or_else(|| "a2r module has no graphics hook".to_string())?;
        let status = hook();
        if status == 0 {
            Ok(())
        } else {
            if let Some(fault) = self.host.borrow_mut().failure.take() {
                return Err(fault.to_string());
            }
            Err(format!("a2r graphics hook failed with status {status}"))
        }
    }

    pub fn run_graphics_hook(&self, provider: Box<dyn AgeGfxHost>) -> Result<(), MapError> {
        let hook = self.hook.ok_or_else(|| {
            MapError::new("tilemap.a2r.gfx-hook", "a2r module has no graphics hook")
        })?;
        self.host.borrow_mut().graphics = Some(provider);
        let status = hook();
        let mut host = self.host.borrow_mut();
        host.graphics = None;
        if let Some(fault) = host.failure.take() {
            return Err(fault);
        }
        if status != 0 {
            return Err(MapError::new(
                "tilemap.gfx-hook",
                format!("a2r graphics hook failed with status {status}"),
            ));
        }
        Ok(())
    }

    pub fn dispatch_message(&mut self, message: &str) -> Result<(), MapError> {
        let entry = self
            .module
            .receipt
            .entries
            .iter()
            .find(|entry| entry.kind == "handler" && entry.msg.as_deref() == Some(message))
            .ok_or_else(|| map_error(format!("unknown A2R scene message {message:?}")))?;
        if !entry.params.is_empty() {
            return Err(map_error(format!(
                "unsupported A2R scene message frame {message:?}"
            )));
        }
        let library = self
            .library
            .as_ref()
            .ok_or_else(|| map_error("a2r guest is closed"))?;
        let call: HandlerEntry = unsafe {
            *library
                .get(entry.symbol.as_bytes())
                .map_err(|e| map_error(format!("A2R handler `{message}`: {e}")))?
        };
        let status = call();
        if let Some(failure) = self.host.borrow_mut().failure.take() {
            return Err(failure);
        }
        if status != 0 {
            return Err(map_error(format!(
                "A2R handler `{message}` failed with status {status}"
            )));
        }
        Ok(())
    }

    pub(crate) fn dispatch_scene_event(
        &mut self,
        message: &str,
        args: &[SceneEventArg<'_>],
    ) -> Result<(), MapError> {
        let entry = self
            .module
            .receipt
            .entries
            .iter()
            .find(|entry| entry.kind == "handler" && entry.msg.as_deref() == Some(message))
            .ok_or_else(|| map_error(format!("unknown A2R Wave 2 scene message {message:?}")))?;
        if entry.params.is_empty() {
            return self.dispatch_message(message);
        }
        if self.module.profile != AssetProfile::Wave2
            || !w2::matches_event_payload(message, &entry.payload)
            || entry.symbol != format!("a2r.w2.call.{}.v1", entry.ordinal)
            || entry.params != ["i64", "i32"]
        {
            return Err(map_error(format!(
                "invalid A2R Wave 2 scene message {message:?}"
            )));
        }
        let library = self
            .library
            .as_ref()
            .ok_or_else(|| map_error("a2r guest is closed"))?;
        // The Wave 2 receipt verifies the export and its pointer/count frame.
        let call: unsafe extern "C" fn(*const i64, i32) -> i32 = unsafe {
            *library
                .get(entry.symbol.as_bytes())
                .map_err(|error| map_error(format!("A2R handler `{message}`: {error}")))?
        };
        let status = w2::with_event_words(message, args, |words| {
            // The borrowed UTF-8 and the packed words live through the call.
            unsafe { call(words.as_ptr(), words.len() as i32) }
        })
        .map_err(map_error)?;
        if let Some(failure) = self.host.borrow_mut().failure.take() {
            return Err(failure);
        }
        if status != 0 {
            return Err(map_error(format!(
                "A2R handler `{message}` failed with status {status}"
            )));
        }
        Ok(())
    }

    pub fn dispatch_tick(&mut self) -> Result<(), MapError> {
        let has_tick = self
            .module
            .receipt
            .entries
            .iter()
            .any(|entry| entry.kind == "handler" && entry.msg.as_deref() == Some("Life.Tick"));
        if has_tick {
            self.dispatch_message("Life.Tick")?;
        }
        Ok(())
    }

    /// Execute one tick candidate (`Life.Tick` + host check). If either fails,
    /// rebuild a clean DLL instance and replay `accepted_ticks` so per-DLL
    /// static state never leaks a rejected candidate.
    pub fn tick_with<T, F>(
        &mut self,
        asset_root: &Path,
        accepted_ticks: u64,
        check: F,
    ) -> Result<T, MapError>
    where
        F: FnOnce(&Self) -> Result<T, MapError>,
    {
        let outcome = self.dispatch_tick().and_then(|()| check(self));
        if outcome.is_err() {
            if let Ok(mut restored) = self.reopen(asset_root) {
                let mut ok = true;
                for _ in 0..accepted_ticks {
                    if restored.dispatch_tick().is_err() {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    *self = restored;
                }
            }
        }
        outcome
    }

    /// Rebuild a new A2R module from an edited unit source. Prebuilt modules
    /// (`--a2r-load`) have no build context and refuse source edits by name.
    pub fn replace_module(
        &self,
        id: &str,
        source: &str,
    ) -> Result<Rc<A2rAssetModule>, MapError> {
        let module = &self.module;
        let compiler = module
            .compiler
            .as_ref()
            .ok_or_else(|| map_error("prebuilt A2R module cannot compile source edits"))?;
        let mut sources = module.sources.clone();
        let (_, text) = sources
            .iter_mut()
            .find(|(name, _)| name == id)
            .ok_or_else(|| MapError::new("source.session.module-unknown", id))?;
        *text = source.to_owned();
        let revision = RevisionOutput::new(&compiler.output_root)?;
        A2rAssetModule::build_revision(
            sources,
            &module.entry,
            compiler.clone(),
            module.profile,
            Some(revision),
        )
        .map_err(map_error)
    }

    fn scene_symbol(&self, row: &str, attr: &str, axis: Option<u32>) -> Option<&A2rSceneRead> {
        self.module
            .receipt
            .scene_reads
            .iter()
            .find(|read| (read.row.as_str(), read.attr.as_str(), read.axis) == (row, attr, axis))
    }

    pub fn scene_value(
        &self,
        row: &str,
        attr: &str,
        axis: Option<usize>,
    ) -> Result<ace_av_core::contract::Value, String> {
        let read = self
            .scene_symbol(row, attr, axis.map(|axis| axis as u32))
            .ok_or_else(|| format!("missing A2R scene evaluator {row}.{attr}[{axis:?}]"))?;
        match read.kind.as_str() {
            "str" => {
                let call: SceneText = unsafe {
                    *self
                        .library
                        .as_ref()
                        .expect("guest library")
                        .get(read.symbol.as_bytes())
                        .map_err(|e| e.to_string())?
                };
                let needed = call(std::ptr::null_mut(), 0);
                if needed <= i32::MIN / 2 {
                    return Err(format!("A2R text evaluator status {needed}"));
                }
                if needed == 0 {
                    return Ok(ace_av_core::contract::Value::Str(
                        ace_av_core::owned_text::StrArena::new().alloc(b""),
                    ));
                }
                if needed > 0 {
                    return Err("A2R text evaluator did not size the buffer".into());
                }
                let mut bytes = vec![0u8; (-needed) as usize];
                let written = call(bytes.as_mut_ptr(), bytes.len() as i32);
                if written < 0 || written as usize > bytes.len() {
                    return Err("A2R text evaluator wrote an invalid length".into());
                }
                bytes.truncate(written as usize);
                let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
                Ok(ace_av_core::contract::Value::Str(
                    ace_av_core::owned_text::StrArena::new().alloc(text.as_bytes()),
                ))
            }
            kind => {
                let call: SceneScalar = unsafe {
                    *self
                        .library
                        .as_ref()
                        .expect("guest library")
                        .get(read.symbol.as_bytes())
                        .map_err(|e| e.to_string())?
                };
                let word = call();
                if word == i64::MIN {
                    return Err(format!("A2R scene evaluator {row}.{attr} failed"));
                }
                match kind {
                    "f32" => Ok(ace_av_core::contract::Value::F32(f32::from_bits(
                        word as u32,
                    ))),
                    "bool" => Ok(ace_av_core::contract::Value::Bool(word != 0)),
                    "i32" => Ok(ace_av_core::contract::Value::I32(word as i32)),
                    other => Err(format!("A2R scene kind `{other}` is not readable")),
                }
            }
        }
    }

    pub fn batch_values(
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
            .find(|r| r.row == row && r.attr == attr)
            .ok_or_else(|| format!("missing A2R batch evaluator {row}.{attr}"))?;
        if read.width as usize != width {
            return Err(format!(
                "A2R batch evaluator {row}.{attr} width {} does not match expected {width}",
                read.width
            ));
        }
        let library = self.library.as_ref().ok_or("a2r guest is closed")?;
        let call: extern "C" fn(i32, u32, *mut f32, i32) -> i32 = unsafe {
            *library
                .get(read.symbol.as_bytes())
                .map_err(|e| format!("A2R batch evaluator {row}.{attr}: {e}"))?
        };
        let t_bits = t.to_bits();
        let cap = i32::try_from(width)
            .map_err(|_| format!("A2R batch evaluator {row}.{attr} width overflow"))?;
        let mut rows = Vec::with_capacity(count);
        let mut buf = vec![0.0_f32; width];
        for i in 0..count {
            let i_arg =
                i32::try_from(i).map_err(|_| format!("A2R batch index {i} exceeds i32::MAX"))?;
            let n = call(i_arg, t_bits, buf.as_mut_ptr(), cap);
            if n != cap {
                return Err(format!(
                    "A2R batch evaluator {row}.{attr}[{i}] returned invalid length or status {n}"
                ));
            }
            rows.push(buf.clone());
        }
        Ok(rows)
    }

    pub fn model_registry(&self) -> assets::Registry {
        model_registry(&self.host.borrow().admitted)
    }

    pub fn model_at(&self, path: &str) -> Option<Arc<assets::Asset>> {
        match self.host.borrow().admitted.get(path) {
            Some(ImportedAsset::Model(model)) => Some(Arc::clone(model)),
            _ => None,
        }
    }

    pub fn module_sha256(&self) -> &str {
        self.module.module_sha256()
    }

    pub fn hierarchy_read_name(ordinal: usize, row: &str) -> String {
        hierarchy_scene_read_name(ordinal, row)
    }

    /// PLAN-1193: open a Topdown2D A2R guest (`a2r.mod/1`) whose `a2r.init.v1`
    /// admits `image2d.png` through the bound host table.
    pub fn open_topdown(module: Rc<A2rAssetModule>, asset_root: &Path) -> Result<Self, String> {
        Self::open(module, asset_root)
    }

    /// Run `Life.Tick` in the compiled A2R cdylib with `provider` bound for
    /// synchronous graphics / instance-dispatch callbacks.
    pub fn tick_with_graphics(&mut self, provider: Box<dyn AgeGfxHost>) -> Result<(), MapError> {
        self.dispatch_message_with_graphics("Life.Tick", Some(provider))
    }

    /// Run any declared unit message handler (`Life.Tick`, `RouteTouch`, `Touch`, ...)
    /// in the compiled A2R cdylib with an optional synchronous graphics provider.
    pub fn dispatch_message_with_graphics(
        &mut self,
        message: &str,
        provider: Option<Box<dyn AgeGfxHost>>,
    ) -> Result<(), MapError> {
        self.host.borrow_mut().graphics = provider;
        let _guard = A2rGraphicsGuard(Rc::clone(&self.host));
        self.dispatch_message(message)
    }

    /// Invoke `a2r.hook.result.v1` (e.g. `load_atlas`, `load_missing`, `sweep_only`)
    /// and decode its `i32` return value from the compiled A2R cdylib.
    pub fn run_graphics_hook_i32(
        &self,
        provider: Option<Box<dyn AgeGfxHost>>,
    ) -> Result<i32, MapError> {
        let hook = self.hook_result.ok_or_else(|| {
            MapError::new(
                "topdown.a2r.gfx-hook",
                "a2r module has no result-bearing graphics hook",
            )
        })?;
        self.host.borrow_mut().graphics = provider;
        let _guard = A2rGraphicsGuard(Rc::clone(&self.host));
        let mut buf = [0u8; 4];
        let status = hook(buf.as_mut_ptr(), 4);
        if let Some(fault) = self.host.borrow_mut().failure.take() {
            return Err(fault);
        }
        if status != 4 {
            return Err(MapError::new(
                "topdown.a2r.gfx-hook",
                format!("a2r graphics hook failed with status {status}"),
            ));
        }
        Ok(i32::from_le_bytes(buf))
    }

    pub fn read_i32(&self, name: &str) -> Result<i32, String> {
        let library = self.library.as_ref().ok_or("a2r guest is closed")?;
        let cell = self
            .module
            .receipt
            .cells
            .iter()
            .find(|cell| {
                cell.name == name && cell.width == 4 && matches!(cell.ty.as_str(), "int" | "i32")
            })
            .ok_or_else(|| format!("missing A2R integer cell {name:?}"))?;
        let getter: CellEntry = unsafe {
            *library
                .get(cell.symbol.as_bytes())
                .map_err(|e| format!("A2R cell `{name}`: {e}"))?
        };
        Ok(getter() as i32)
    }

    pub fn read_f32(&self, name: &str) -> Result<f32, String> {
        let library = self.library.as_ref().ok_or("a2r guest is closed")?;
        let cell = self
            .module
            .receipt
            .cells
            .iter()
            .find(|cell| {
                cell.name == name
                    && cell.width == 4
                    && matches!(cell.ty.as_str(), "float" | "f32")
            })
            .ok_or_else(|| format!("missing A2R float cell {name:?}"))?;
        let getter: CellEntry = unsafe {
            *library
                .get(cell.symbol.as_bytes())
                .map_err(|e| format!("A2R cell `{name}`: {e}"))?
        };
        Ok(f32::from_bits(getter() as u32))
    }

    pub fn admitted_image(&self, path: &str) -> Option<Image2D> {
        match self.host.borrow().admitted.get(path) {
            Some(ImportedAsset::Image(image)) => Some(image.clone()),
            _ => None,
        }
    }

    pub fn cell_names(&self) -> Vec<String> {
        self.module
            .receipt
            .cells
            .iter()
            .map(|c| c.name.clone())
            .collect()
    }
}

impl Drop for A2rAssetGuest {
    fn drop(&mut self) {
        if let Some(checkpoint) = self.checkpoint {
            (checkpoint.release)();
        }
        // Unload FIRST: Windows refuses to delete a mapped image.
        if let Some(library) = self.library.take() {
            drop(library);
        }
        let _ = std::fs::remove_file(&self.copy);
    }
}
