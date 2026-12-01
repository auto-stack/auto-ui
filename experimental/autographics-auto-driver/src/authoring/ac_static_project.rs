//! Use a static project's native resource initializers with the authoring loader.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use ace_av_core::contract::Value;
use ace_core::source::{
    age_h0::LegacyWidgetAlias,
    age_package::{
        compile_age_package, AgePackageComponent, AgePackageDescription, AgeResourceTarget,
        AgeSceneElement, AgeViewExit,
    },
    age_resources::{
        CAP_AGE2D_RESOURCE, CAP_AGE3D_RESOURCE, MATERIAL2D_SCENE_RGBA, MODEL3D_GLB_SYMBOL,
    },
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    materials: Vec<MaterialBinding>,
}

impl NativeProjectIdentity {
    pub fn has_materials(&self) -> bool {
        !self.materials.is_empty()
    }
}

#[derive(Serialize)]
struct MaterialBinding {
    row: String,
    resource: String,
    rgba: [f32; 4],
}

pub struct StaticProject {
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

impl StaticProject {
    pub fn load(scene: &Path, modules: &ModuleInput, entry: &str) -> Result<Self, String> {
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
            CAP_AGE2D_RESOURCE,
            CAP_AGE3D_RESOURCE,
        ]
        .map(str::to_owned);
        let package = compile_age_package(
            &inputs,
            &format!("app::{entry}"),
            LegacyWidgetAlias::Reject,
            &capabilities,
        )
        .map_err(|diagnostics| format!("AC static package: {diagnostics:?}"))?;
        let description = &package.description;
        let component = description
            .components
            .iter()
            .find(|component| component.module == description.entry)
            .ok_or("missing AC static project entry component")?;
        if !is_static(component) || !component.params.is_empty() {
            return Err("AC static project requires a stateless root scene".into());
        }
        let profile = match component.exits.as_slice() {
            [AgeViewExit::View2d] => AssetProfile::Material,
            [AgeViewExit::View3d] if component.scene.iter().all(|row| row.kind == "model3d") => {
                AssetProfile::Model
            }
            _ => return Err("AC static project requires shape2d or model3d rows".into()),
        };
        let module = match modules {
            ModuleInput::Build(output) => {
                AcAssetModule::build_with_profile(sources, entry, output, profile)
            }
            ModuleInput::Prebuilt(directory) => {
                AcAssetModule::load_with_profile(sources, entry, directory, profile)
            }
        }
        .map_err(|error| error.to_string())?;
        let guest =
            AcAssetGuest::open(module, root, description).map_err(|error| error.to_string())?;
        let machine_assets = guest.model_registry();
        let (mut document, assets, behavior, storage) =
            Storage::load_project(scene, &machine_assets)?;
        if behavior.is_some()
            || !document.groups.is_empty()
            || document.assets.len() != machine_assets.len()
        {
            return Err("AC product scene does not match its static source closure".into());
        }
        let mut identity = NativeProjectIdentity {
            module_sha256: guest.module_sha256().to_owned(),
            bindings: Vec::new(),
            materials: Vec::new(),
        };
        if matches!(profile, AssetProfile::Material) {
            identity.materials = bind_materials(description, component, &guest, &mut document)?;
        } else {
            identity.bindings = bind_models(description, component, &guest, &document, &assets)?;
        }
        Ok(Self {
            document,
            assets,
            storage,
            identity,
        })
    }
}

fn is_static(component: &AgePackageComponent) -> bool {
    component.fields.is_empty()
        && component.handler_msgs.is_empty()
        && component.messages.is_empty()
        && !component.scene.is_empty()
}

fn row_resource<'a>(
    component: &'a AgePackageComponent,
    row: &str,
    attr: &str,
) -> Result<&'a AgeResourceTarget, String> {
    component
        .resource_refs
        .iter()
        .find(|reference| reference.row == row && reference.attr == attr)
        .map(|reference| &reference.target)
        .ok_or_else(|| format!("missing checked resource binding for {row}.{attr}"))
}

fn bind_models(
    description: &AgePackageDescription,
    component: &AgePackageComponent,
    guest: &AcAssetGuest,
    document: &Document,
    assets: &assets::Registry,
) -> Result<Vec<ModelBinding>, String> {
    if document.objects.len() != component.scene.len() {
        return Err("AC model product rows differ from the static source closure".into());
    }
    let mut bindings = Vec::with_capacity(document.objects.len());
    for (row, object) in component.scene.iter().zip(&document.objects) {
        let AgeResourceTarget::Resource { module, name, port } =
            row_resource(component, &row.name, "model")?
        else {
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
    Ok(bindings)
}

fn bind_materials(
    description: &AgePackageDescription,
    component: &AgePackageComponent,
    guest: &AcAssetGuest,
    document: &mut Document,
) -> Result<Vec<MaterialBinding>, String> {
    let mut targets = Vec::new();
    for row in &component.scene {
        match &row.element {
            AgeSceneElement::Shape2d => {
                targets.push((
                    row.name.clone(),
                    row_resource(component, &row.name, "material")?,
                ));
            }
            AgeSceneElement::Node { module, node } => {
                let child = description
                    .components
                    .iter()
                    .find(|child| &child.module == module && &child.name == node)
                    .ok_or("missing checked shape component")?;
                if !is_static(child) || child.exits != [AgeViewExit::View2d] {
                    return Err("AC static shape instances require a stateless view-2d".into());
                }
                for shape in &child.scene {
                    if shape.element != AgeSceneElement::Shape2d {
                        return Err("AC static shape instances require shape2d leaves".into());
                    }
                    let target = match row_resource(child, &shape.name, "material")? {
                        AgeResourceTarget::Param { name, .. } => {
                            row_resource(component, &row.name, name)?
                        }
                        target => target,
                    };
                    targets.push((format!("{}.{}", row.name, shape.name), target));
                }
            }
            _ => return Err("AC static material project requires shape2d rows".into()),
        }
    }
    if document.objects.len() != targets.len() {
        return Err("AC material product rows differ from the static source closure".into());
    }
    let state = guest.state();
    let mut bindings = Vec::with_capacity(targets.len());
    for ((row, target), object) in targets.into_iter().zip(&mut document.objects) {
        let AgeResourceTarget::Resource { module, name, port } = target else {
            return Err(format!("shape {row:?} needs a module material declaration"));
        };
        if port != "Material2D" || !object.kind.is_2d() || object.name != row {
            return Err(format!("AC material binding differs for shape {row:?}"));
        }
        let resource = format!("{module}::{name}");
        let mut rgba = [0.0; 4];
        for (axis, channel) in rgba.iter_mut().enumerate() {
            let Value::F32(value) =
                state.scene_value(&resource, MATERIAL2D_SCENE_RGBA, Some(axis))?
            else {
                return Err(format!("AC material {resource} did not return Float"));
            };
            *channel = value;
        }
        if object.rgba != rgba {
            return Err(format!(
                "generated color differs from AC material for shape {row:?}"
            ));
        }
        object.rgba = rgba;
        bindings.push(MaterialBinding {
            row,
            resource,
            rgba,
        });
    }
    Ok(bindings)
}
