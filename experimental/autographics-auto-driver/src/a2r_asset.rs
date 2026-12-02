//! PLAN-1103: the AGE A2R asset guest.
//!
//! Same products, same host services, different producer: the package event
//! program is lowered by `ace-a2x-rust` into a Rust cdylib (`a2r.mod/1`)
//! instead of machine code. The host keeps the resource admission, GPU and
//! scene machinery; the generated module owns init, resources, state and
//! handlers. Scene reads (material RGBA / hierarchy / editor transforms) are
//! exported by ordinal and consumed by the existing static-project binder.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use ace_av::age_package::project_scene_asset_rows;
use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::age_package::{
    compile_age_package, compile_age_package_event_program, hierarchy_scene_read_name,
    AgePackageDescription, AgeSceneElement, AgeViewExit,
};
use ace_core::source::packages::{
    PackageModuleInput, GENERATED_WORLD_CAPABILITY, PACKAGES_CAPABILITY,
};
use ace_native::acmod_host::{self as host};
use serde::{Deserialize, Serialize};

use crate::ac_asset::{asset_call, model_registry, AssetHost, AssetProfile};
use crate::authoring::assets;

const MODULE_ABI: &str = "a2r.mod/1";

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
pub struct A2rUnit {
    pub key: String,
    pub sha256: String,
}

pub struct A2rAssetModule {
    pub sources: Vec<(String, String)>,
    pub entry: String,
    pub profile: AssetProfile,
    pub receipt: A2rReceipt,
    pub description: AgePackageDescription,
    directory: PathBuf,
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

fn caps_for(profile: AssetProfile) -> Vec<String> {
    let mut caps: Vec<String> = [PACKAGES_CAPABILITY, "ac.runtime.text.v1"]
        .into_iter()
        .chain(profile.capabilities().iter().copied())
        .map(str::to_owned)
        .collect();
    caps.push(GENERATED_WORLD_CAPABILITY.to_string());
    caps
}

fn module_program(
    units: &[PackageModuleInput],
    entry: &str,
    profile: AssetProfile,
) -> Result<
    (
        ace_core::source::age_component::ComponentEventProgram,
        String,
    ),
    String,
> {
    let caps = caps_for(profile);
    let mut checked = compile_age_package_event_program(
        units,
        &format!("app::{entry}"),
        LegacyWidgetAlias::Reject,
        &caps,
        None,
        true,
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

impl A2rAssetModule {
    pub fn build(
        sources: Vec<(String, String)>,
        entry: &str,
        output: &Path,
        profile: AssetProfile,
    ) -> Result<Rc<Self>, String> {
        Self::build_with_hook(sources, entry, output, profile, None)
    }

    pub fn build_with_hook(
        sources: Vec<(String, String)>,
        entry: &str,
        output: &Path,
        profile: AssetProfile,
        hook: Option<&str>,
    ) -> Result<Rc<Self>, String> {
        std::fs::create_dir_all(output).map_err(|e| e.to_string())?;
        let output = output.canonicalize().map_err(|e| e.to_string())?;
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
            &caps_for(profile),
        )
        .map_err(|diagnostics| format!("a2r asset package: {diagnostics:?}"))?
        .description;
        let (program, input_hash) = module_program(&units, entry, profile)
            .map_err(|diagnostics| format!("a2r asset event program: {diagnostics:?}"))?;
        let source_sha = sources
            .iter()
            .find(|(id, _)| id == entry)
            .map(|(_, source)| sha256_hex(source.as_bytes()))
            .unwrap_or_default();
        let assembled = ace_a2x_rust::assemble_event_program_module_with_hook(
            &program,
            &source_sha,
            &input_hash,
            hook,
        )
        .map_err(|reject| format!("a2r module: {reject:?}"))?;
        let stem: String = entry
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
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
            units: sources
                .iter()
                .map(|(id, source)| A2rUnit {
                    key: format!("app::{id}"),
                    sha256: sha256_hex(source.as_bytes()),
                })
                .collect(),
        };
        std::fs::write(
            output.join(format!("{stem}.a2rmod.json")),
            serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        Ok(Rc::new(Self {
            sources,
            entry: entry.to_string(),
            profile,
            receipt,
            description,
            directory: output,
        }))
    }

    pub fn load(
        sources: Vec<(String, String)>,
        entry: &str,
        directory: &Path,
        profile: AssetProfile,
    ) -> Result<Rc<Self>, String> {
        let directory = directory.canonicalize().map_err(|e| e.to_string())?;
        let stem: String = entry
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let text = std::fs::read_to_string(directory.join(format!("{stem}.a2rmod.json")))
            .map_err(|e| e.to_string())?;
        let receipt: A2rReceipt = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if receipt.abi != MODULE_ABI {
            return Err(format!("a2r.module.mismatch: abi `{}`", receipt.abi));
        }
        let bytes =
            std::fs::read(directory.join(&receipt.module.file)).map_err(|e| e.to_string())?;
        if sha256_hex(&bytes) != receipt.module.sha256 {
            return Err("a2r.module.mismatch: module bytes differ".into());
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
            &caps_for(profile),
        )
        .map_err(|diagnostics| format!("a2r asset package: {diagnostics:?}"))?
        .description;
        Ok(Rc::new(Self {
            sources,
            entry: entry.to_string(),
            profile,
            receipt,
            description,
            directory,
        }))
    }

    pub fn module_sha256(&self) -> &str {
        &self.receipt.module.sha256
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct A2rHostArg {
    kind: u32,
    a: u64,
    b: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct A2rHostFrame {
    argc: u32,
    status: i32,
    args: [A2rHostArg; 4],
    out: A2rHostArg,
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
    let frame = unsafe { &mut *frame };
    let mut host = ace_native::acmod_host::HostFrame {
        argc: frame.argc,
        status: frame.status,
        args: [ace_native::acmod_host::HostArg::default(); 4],
        out: ace_native::acmod_host::HostArg::default(),
    };
    for (target, source) in host.args.iter_mut().zip(frame.args.iter()) {
        *target = ace_native::acmod_host::HostArg {
            kind: source.kind,
            a: source.a,
            b: source.b,
        };
    }
    let status = asset_call(context, service, sequence, &mut host);
    frame.status = host.status;
    frame.out = A2rHostArg {
        kind: host.out.kind,
        a: host.out.a,
        b: host.out.b,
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
}

impl A2rAssetGuest {
    pub fn open(module: Rc<A2rAssetModule>, asset_root: &Path) -> Result<Self, String> {
        let stem = module
            .receipt
            .module
            .file
            .strip_suffix(".a2rmod.dll")
            .ok_or("a2r module: bad file name")?;
        let mut origins = BTreeMap::new();
        for resource in &module.description.resources {
            if Some(resource.op.as_str()) == module.profile.resource_symbol() {
                if let (Some(path), Some(span)) = (&resource.symbol, resource.path_span) {
                    origins.insert(
                        path.clone(),
                        format!("{} @{}..{}", resource.module, span.start, span.end),
                    );
                }
            }
        }
        let mut animated_paths = BTreeSet::new();
        if matches!(module.profile, AssetProfile::Clips) {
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
            abi: host::MODEL_TABLE_ABI,
            count: host::SERVICES.len() as u32,
            ctx: context,
            call: Some(a2r_call),
            resolve: Some(a2r_resolve),
        });
        let source = module.directory.join(&module.receipt.module.file);
        let copy = module
            .directory
            .join(format!("{stem}.{}.a2rmod.dll", std::process::id()));
        std::fs::copy(&source, &copy).map_err(|e| e.to_string())?;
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
        let hook: Option<extern "C" fn() -> i32> = unsafe {
            library
                .as_ref()
                .unwrap()
                .get::<extern "C" fn() -> i32>(b"a2r.hook.v1")
                .ok()
                .map(|symbol| *symbol)
        };
        let mut guest = Self {
            module,
            copy,
            library,
            host,
            table,
            init,
            bind,
            hook,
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
        Ok(guest)
    }

    fn scene_symbol(&self, row: &str, attr: &str, axis: Option<u32>) -> Option<&A2rSceneRead> {
        self.module
            .receipt
            .scene_reads
            .iter()
            .find(|read| (read.row.as_str(), read.attr.as_str(), read.axis) == (row, attr, axis))
    }

    pub fn call_hook(&mut self) -> Result<(), String> {
        let hook = self
            .hook
            .ok_or_else(|| "a2r module has no graphics hook".to_string())?;
        let status = hook();
        if status == 0 {
            Ok(())
        } else {
            Err(format!("a2r graphics hook failed with status {status}"))
        }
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

    pub fn model_registry(&self) -> assets::Registry {
        model_registry(&self.host.borrow().admitted)
    }

    pub fn model_at(&self, path: &str) -> Option<Arc<assets::Asset>> {
        match self.host.borrow().admitted.get(path) {
            Some(crate::ac_asset::ImportedAsset::Model(model)) => Some(Arc::clone(model)),
            _ => None,
        }
    }

    pub fn module_sha256(&self) -> &str {
        self.module.module_sha256()
    }

    pub fn hierarchy_read_name(ordinal: usize, row: &str) -> String {
        hierarchy_scene_read_name(ordinal, row)
    }
}

impl Drop for A2rAssetGuest {
    fn drop(&mut self) {
        // Unload FIRST: Windows refuses to delete a mapped image.
        if let Some(library) = self.library.take() {
            drop(library);
        }
        let _ = std::fs::remove_file(&self.copy);
    }
}
