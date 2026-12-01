//! Use a static project's native resource initializers with the authoring loader.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use ace_core::source::{
    age_h0::LegacyWidgetAlias,
    age_package::{compile_age_package, AgeResourceTarget, AgeViewExit},
    age_resources::{CAP_AGE3D_RESOURCE, MODEL3D_GLB_SYMBOL},
    packages::{PackageModuleInput, PACKAGES_CAPABILITY},
};
use serde::Serialize;

use super::{
    assets,
    document::{Document, Kind},
    storage::Storage,
};
use crate::ac_asset::{AcAssetGuest, AcAssetModule, AssetProfile};

pub enum ModuleInput {
    Build(PathBuf),
    Prebuilt(PathBuf),
}

#[derive(Serialize)]
pub struct ModelBinding {
    row: String,
    sha256: String,
    byte_length: usize,
}

#[derive(Serialize)]
pub struct NativeProjectIdentity {
    module_sha256: String,
    bindings: Vec<ModelBinding>,
}

pub struct StaticModelProject {
    pub document: Document,
    pub assets: assets::Registry,
    pub storage: Storage,
    pub identity: NativeProjectIdentity,
}

fn read_source(path: &Path) -> Result<String, String> {
    assets::regular_path(path, false)?;
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    if !file
        .metadata()
        .map_err(|error| error.to_string())?
        .is_file()
    {
        return Err(format!(
            "expected a regular source file: {}",
            path.display()
        ));
    }
    let mut contents = String::new();
    file.take(assets::MAX_JSON as u64 + 1)
        .read_to_string(&mut contents)
        .map_err(|error| error.to_string())?;
    if contents.len() > assets::MAX_JSON {
        return Err(format!(
            "source file exceeds the size limit: {}",
            path.display()
        ));
    }
    Ok(contents)
}

impl StaticModelProject {
    pub fn load(scene: &Path, modules: &ModuleInput) -> Result<Self, String> {
        let root = scene
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let closure = root.join("closure");
        assets::regular_path(&closure, false)?;
        let mut sources = Vec::new();
        for entry in fs::read_dir(closure).map_err(|error| error.to_string())? {
            let path = entry.map_err(|error| error.to_string())?.path();
            if path.extension().and_then(|suffix| suffix.to_str()) == Some("at") {
                let name = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .ok_or("invalid source module name")?;
                sources.push((name.to_owned(), read_source(&path)?));
            }
        }
        sources.sort_unstable_by(|left, right| left.0.cmp(&right.0));
        let inputs: Vec<_> = sources
            .iter()
            .map(|(name, source)| PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: name.clone(),
                source: source.clone(),
                provider: None,
            })
            .collect();
        let capabilities = [
            PACKAGES_CAPABILITY,
            "ac.runtime.text.v1",
            CAP_AGE3D_RESOURCE,
        ]
        .map(str::to_owned);
        let package = compile_age_package(
            &inputs,
            "app::main",
            LegacyWidgetAlias::Reject,
            &capabilities,
        )
        .map_err(|diagnostics| format!("AC model package: {diagnostics:?}"))?;
        let description = &package.description;
        let [component] = description.components.as_slice() else {
            return Err("AC model project requires one static view-3d component".into());
        };
        if component.exits != [AgeViewExit::View3d]
            || !component.fields.is_empty()
            || !component.handler_msgs.is_empty()
            || !component.params.is_empty()
            || component.scene.is_empty()
            || component.scene.iter().any(|row| row.kind != "model3d")
        {
            return Err("AC model project requires static model3d rows".into());
        }
        let module = match modules {
            ModuleInput::Build(output) => {
                AcAssetModule::build_with_profile(sources, "main", output, AssetProfile::Model)
            }
            ModuleInput::Prebuilt(directory) => {
                AcAssetModule::load_with_profile(sources, "main", directory, AssetProfile::Model)
            }
        }
        .map_err(|error| error.to_string())?;
        let guest =
            AcAssetGuest::open(module, root, description).map_err(|error| error.to_string())?;
        let machine_assets = guest.model_registry();
        let (document, assets, behavior, storage) = Storage::load_project(scene, &machine_assets)?;
        if behavior.is_some()
            || !document.groups.is_empty()
            || document.objects.len() != component.scene.len()
            || document.assets.len() != machine_assets.len()
        {
            return Err("AC model product scene does not match its static source closure".into());
        }
        let mut bindings = Vec::with_capacity(document.objects.len());
        for (row, object) in component.scene.iter().zip(&document.objects) {
            let reference = component
                .resource_refs
                .iter()
                .find(|reference| reference.row == row.name && reference.attr == "model")
                .ok_or("missing checked model3d row binding")?;
            let AgeResourceTarget::Resource { module, name, port } = &reference.target else {
                return Err("model3d row needs a module resource declaration".into());
            };
            let path = description
                .resources
                .iter()
                .find(|resource| {
                    &resource.module == module
                        && &resource.name == name
                        && &resource.port == port
                        && resource.op == MODEL3D_GLB_SYMBOL
                })
                .and_then(|resource| resource.symbol.as_deref())
                .ok_or("model3d row needs a declared GLB path")?;
            let model = guest
                .model_at(path)
                .ok_or("model3d asset was not admitted by AC")?;
            let wanted = model.identity.key();
            if object.name != row.name
                || object.kind != Kind::Model
                || object.resource.as_deref() != Some(wanted.as_str())
                || assets
                    .get(&wanted)
                    .is_none_or(|loaded| !std::sync::Arc::ptr_eq(loaded, &model))
            {
                return Err(format!(
                    "AC resource binding differs for model3d row {:?}",
                    row.name
                ));
            }
            bindings.push(ModelBinding {
                row: row.name.clone(),
                sha256: model.identity.sha256.clone(),
                byte_length: model.identity.byte_length,
            });
        }
        let identity = NativeProjectIdentity {
            module_sha256: guest.module_sha256().to_owned(),
            bindings,
        };
        Ok(Self {
            document,
            assets,
            storage,
            identity,
        })
    }
}
