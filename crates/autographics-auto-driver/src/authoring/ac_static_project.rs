//! Use a static project's native resource initializers with the authoring loader.

use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use ace_av_core::contract::Value;
use ace_core::source::{
    age_h0::LegacyWidgetAlias,
    age_package::{
        compile_age_package, hierarchy_scene_read_name, AgePackageComponent, AgePackageDescription,
        AgeResourceTarget, AgeSceneElement, AgeSceneRow, AgeViewExit,
    },
    age_resources::{
        CAP_AGE2D_RESOURCE, CAP_AGE3D_RESOURCE, MATERIAL2D_SCENE_RGBA, MODEL3D_GLB_SYMBOL,
    },
    packages::{PackageModuleInput, PACKAGES_CAPABILITY},
};
use serde::Serialize;

use super::{
    assets,
    document::{Dimension, Document, Kind, Object},
    host::Host,
    storage::Storage,
};
use crate::ac_asset::{AcAssetGuest, AcAssetModule, AssetProfile, CandidateState};

pub enum ModuleInput {
    Build(PathBuf),
    Prebuilt(PathBuf),
    /// PLAN-1103: build/load a generated Rust A2R module instead of machine code.
    A2rBuild(PathBuf),
    A2rPrebuilt(PathBuf),
}

/// PLAN-1103: the scene reads both producers expose to the static binder.
pub(crate) trait StaticReads {
    fn scene_value(&self, row: &str, attr: &str, axis: Option<usize>) -> Result<Value, String>;
    fn model_registry(&self) -> assets::Registry;
    fn model_at(&self, path: &str) -> Option<std::sync::Arc<assets::Asset>>;
}

impl StaticReads for crate::a2r_asset::A2rAssetGuest {
    fn scene_value(&self, row: &str, attr: &str, axis: Option<usize>) -> Result<Value, String> {
        crate::a2r_asset::A2rAssetGuest::scene_value(self, row, attr, axis)
    }
    fn model_registry(&self) -> assets::Registry {
        crate::a2r_asset::A2rAssetGuest::model_registry(self)
    }
    fn model_at(&self, path: &str) -> Option<std::sync::Arc<assets::Asset>> {
        crate::a2r_asset::A2rAssetGuest::model_at(self, path)
    }
}

impl StaticReads for AcAssetGuest {
    fn scene_value(&self, row: &str, attr: &str, axis: Option<usize>) -> Result<Value, String> {
        self.state().scene_value(row, attr, axis)
    }
    fn model_registry(&self) -> assets::Registry {
        AcAssetGuest::model_registry(self)
    }
    fn model_at(&self, path: &str) -> Option<std::sync::Arc<assets::Asset>> {
        AcAssetGuest::model_at(self, path)
    }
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    hierarchy: Vec<HierarchyBinding>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    editor: Vec<EditorBinding>,
}

impl NativeProjectIdentity {
    pub fn has_materials(&self) -> bool {
        !self.materials.is_empty()
    }

    pub fn report_key(&self) -> &'static str {
        if !self.editor.is_empty() {
            "ac_editor_project"
        } else if !self.hierarchy.is_empty() {
            "ac_hierarchy_project"
        } else if self.has_materials() {
            "ac_material_project"
        } else {
            "ac_model_project"
        }
    }
}

#[derive(Serialize)]
struct MaterialBinding {
    row: String,
    resource: String,
    rgba: [f32; 4],
}

#[derive(Serialize)]
struct HierarchyBinding {
    row: String,
    parent: Option<u64>,
    translation: [f32; 3],
    visible: bool,
}

#[derive(Serialize)]
struct EditorBinding {
    row: String,
    translation: [f32; 3],
    scale: [f32; 3],
    rgba: [f32; 4],
    visible: bool,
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
    pub fn into_host(self) -> Result<(Host, NativeProjectIdentity), String> {
        let mut host = Host::with_project(self.document, self.assets, None)?;
        host.storage = self.storage;
        Ok((host, self.identity))
    }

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
            [AgeViewExit::View3d]
                if component.scene.iter().all(|row| {
                    matches!(
                        row.kind.as_str(),
                        "model3d" | "group3d" | "player3d" | "mob3d"
                    )
                }) =>
            {
                AssetProfile::Model
            }
            [AgeViewExit::View2d, AgeViewExit::View3d]
            | [AgeViewExit::View3d, AgeViewExit::View2d]
                if component.scene.iter().all(|row| {
                    matches!(
                        row.kind.as_str(),
                        "shape2d" | "player3d" | "mob3d" | "cylinder3d"
                    )
                }) =>
            {
                AssetProfile::Editor
            }
            _ => return Err("AC static project requires shape2d or model3d rows".into()),
        };
        let (guest, module_sha256): (Box<dyn StaticReads>, String) = match modules {
            ModuleInput::Build(output) => {
                let module = AcAssetModule::build_with_profile(
                    sources.clone(),
                    entry,
                    output,
                    profile,
                )
                .map_err(|error| error.to_string())?;
                let sha = module.module_sha256().to_owned();
                let guest = AcAssetGuest::open(module, root, description)
                    .map_err(|error| error.to_string())?;
                (Box::new(guest), sha)
            }
            ModuleInput::Prebuilt(directory) => {
                let module = AcAssetModule::load_with_profile(
                    sources.clone(),
                    entry,
                    directory,
                    profile,
                )
                .map_err(|error| error.to_string())?;
                let sha = module.module_sha256().to_owned();
                let guest = AcAssetGuest::open(module, root, description)
                    .map_err(|error| error.to_string())?;
                (Box::new(guest), sha)
            }
            ModuleInput::A2rBuild(output) => {
                let module = crate::a2r_asset::A2rAssetModule::build(
                    sources.clone(),
                    entry,
                    output,
                    profile,
                )?;
                let sha = module.module_sha256().to_owned();
                let guest = crate::a2r_asset::A2rAssetGuest::open(module, root)?;
                (Box::new(guest), sha)
            }
            ModuleInput::A2rPrebuilt(directory) => {
                let module = crate::a2r_asset::A2rAssetModule::load(
                    sources.clone(),
                    entry,
                    directory,
                    profile,
                )?;
                let sha = module.module_sha256().to_owned();
                let guest = crate::a2r_asset::A2rAssetGuest::open(module, root)?;
                (Box::new(guest), sha)
            }
        };
        let machine_assets = guest.model_registry();
        let (mut document, assets, behavior, storage) =
            Storage::load_project(scene, &machine_assets)?;
        if behavior.is_some() || document.assets.len() != machine_assets.len() {
            return Err("AC product scene does not match its static source closure".into());
        }
        let mut identity = NativeProjectIdentity {
            module_sha256,
            bindings: Vec::new(),
            materials: Vec::new(),
            hierarchy: Vec::new(),
            editor: Vec::new(),
        };
        if matches!(profile, AssetProfile::Editor) {
            identity.editor = bind_editor_objects(component, &*guest, &mut document)?;
        } else {
            identity.hierarchy = bind_hierarchy(component, &*guest, &mut document)?;
            if matches!(profile, AssetProfile::Material) {
                identity.materials =
                    bind_materials(description, component, &*guest, &mut document)?;
            } else {
                identity.bindings =
                    bind_models(description, component, &*guest, &document, &assets)?;
                if document.groups.is_empty() && identity.bindings.len() != document.objects.len() {
                    return Err(
                        "AC model product rows differ from the static source closure".into(),
                    );
                }
            }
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
    guest: &dyn StaticReads,
    document: &Document,
    assets: &assets::Registry,
) -> Result<Vec<ModelBinding>, String> {
    let mut bindings = Vec::new();
    for row in component.scene.iter().filter(|row| row.kind == "model3d") {
        let object = document
            .objects
            .iter()
            .find(|object| object.name == row.name)
            .ok_or_else(|| format!("AC model product omits row {:?}", row.name))?;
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
            .ok_or("model3d asset was not admitted")?;
        let wanted = model.identity.key();
        if object.kind != Kind::Model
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

fn is_group(row: &AgeSceneRow) -> bool {
    matches!(row.kind.as_str(), "group2d" | "group3d")
}

fn read_floats(
    guest: &dyn StaticReads,
    row: &str,
    attr: &str,
    out: &mut [f32],
) -> Result<(), String> {
    for (axis, coordinate) in out.iter_mut().enumerate() {
        let Value::F32(value) = guest.scene_value(row, attr, Some(axis))? else {
            return Err(format!("AC {row}.{attr}[{axis}] did not return Float"));
        };
        *coordinate = value;
    }
    Ok(())
}

fn bind_editor_objects(
    component: &AgePackageComponent,
    guest: &dyn StaticReads,
    document: &mut Document,
) -> Result<Vec<EditorBinding>, String> {
    if !document.groups.is_empty() || document.objects.len() != component.scene.len() {
        return Err("AC editor rows differ from the static source closure".into());
    }
    let mut seen = BTreeSet::new();
    let mut bindings = Vec::with_capacity(component.scene.len());
    for (ordinal, row) in component.scene.iter().enumerate() {
        let kind = match row.kind.as_str() {
            "shape2d" => match row
                .cpu
                .iter()
                .find(|(attr, _)| attr == "kind")
                .and_then(|(_, value)| value.as_symbol())
            {
                Some("quad") => Kind::Quad,
                Some("circle") => Kind::Circle,
                _ => {
                    return Err(format!(
                        "AC editor shape {:?} requires circle or quad",
                        row.name
                    ))
                }
            },
            "player3d" => Kind::Player,
            "mob3d" => Kind::Mob,
            "cylinder3d" => Kind::Cylinder,
            _ => return Err(format!("unsupported AC editor row {:?}", row.name)),
        };
        let object = document
            .objects
            .iter_mut()
            .find(|object| object.name == row.name)
            .ok_or_else(|| format!("AC editor omits object {:?}", row.name))?;
        if !seen.insert(object.id) || object.kind != kind || object.parent.is_some() {
            return Err(format!("AC editor row identity differs for {:?}", row.name));
        }
        let native = hierarchy_scene_read_name(ordinal, &row.name);
        let mut projected = Object::new(object.id, kind);
        for (attr, out) in [
            ("position", projected.translation.as_mut_slice()),
            ("scale", projected.scale.as_mut_slice()),
            ("rgba", projected.rgba.as_mut_slice()),
        ] {
            if row.attrs.iter().any(|(key, _)| key == attr) {
                read_floats(guest, &native, attr, out)?;
            }
        }
        if row.attrs.iter().any(|(key, _)| key == "visible") {
            let Value::Bool(value) = guest.scene_value(&native, "visible", None)? else {
                return Err(format!(
                    "AC editor visibility is invalid for {:?}",
                    row.name
                ));
            };
            projected.visible = value;
        }
        if object.translation != projected.translation
            || object.scale != projected.scale
            || object.rgba != projected.rgba
            || object.visible != projected.visible
        {
            return Err(format!(
                "generated editor data differs from AC scene row {:?}",
                row.name
            ));
        }
        object.translation = projected.translation;
        object.scale = projected.scale;
        object.rgba = projected.rgba;
        object.visible = projected.visible;
        bindings.push(EditorBinding {
            row: row.name.clone(),
            translation: object.translation,
            scale: object.scale,
            rgba: object.rgba,
            visible: object.visible,
        });
    }
    Ok(bindings)
}

fn bind_hierarchy(
    component: &AgePackageComponent,
    guest: &dyn StaticReads,
    document: &mut Document,
) -> Result<Vec<HierarchyBinding>, String> {
    let group_count = component.scene.iter().filter(|row| is_group(row)).count();
    if document.groups.len() != group_count {
        return Err("AC hierarchy groups differ from the static source closure".into());
    }
    if group_count == 0 {
        return Ok(Vec::new());
    }
    if document.groups.len() + document.objects.len() != component.scene.len() {
        return Err("AC hierarchy rows differ from the static source closure".into());
    }

    let mut groups = vec![None; component.scene.len()];
    let mut seen = BTreeSet::new();
    let mut bindings = Vec::with_capacity(component.scene.len());
    let dimension = if component.exits == [AgeViewExit::View2d] {
        Dimension::Two
    } else {
        Dimension::Three
    };
    let axes = if dimension == Dimension::Two { 2 } else { 3 };
    for (ordinal, row) in component.scene.iter().enumerate() {
        let parent = row
            .parent_row
            .map(|parent| groups[parent].ok_or("AC hierarchy parent was not admitted"))
            .transpose()?;
        let read_name = hierarchy_scene_read_name(ordinal, &row.name);
        let mut translation = [0.0; 3];
        let mut visible = true;
        let has_attr = |name| row.attrs.iter().any(|(key, _)| key == name);
        if has_attr("position") {
            read_floats(guest, &read_name, "position", &mut translation[..axes])?;
        }
        if has_attr("visible") {
            let Value::Bool(value) = guest.scene_value(&read_name, "visible", None)? else {
                return Err(format!(
                    "AC hierarchy visibility is invalid for {:?}",
                    row.name
                ));
            };
            visible = value;
        }
        let (id, target_parent, target_translation, target_visible) = if is_group(row) {
            let group = document
                .groups
                .iter_mut()
                .find(|group| group.name == row.name && group.dimension == dimension)
                .ok_or_else(|| format!("AC hierarchy omits group {:?}", row.name))?;
            groups[ordinal] = Some(group.id);
            (
                group.id,
                group.parent,
                &mut group.translation,
                &mut group.visible,
            )
        } else {
            let object = document
                .objects
                .iter_mut()
                .find(|object| object.name == row.name)
                .ok_or_else(|| format!("AC hierarchy omits object {:?}", row.name))?;
            let kind_matches = match row.kind.as_str() {
                "shape2d" => object.kind.is_2d(),
                "player3d" => object.kind == Kind::Player,
                "mob3d" => object.kind == Kind::Mob,
                "model3d" => object.kind == Kind::Model,
                _ => false,
            };
            if !kind_matches {
                return Err(format!("AC hierarchy kind differs for {:?}", row.name));
            }
            (
                object.id,
                object.parent,
                &mut object.translation,
                &mut object.visible,
            )
        };
        if !seen.insert(id)
            || target_parent != parent
            || *target_translation != translation
            || *target_visible != visible
        {
            return Err(format!(
                "generated hierarchy differs from AC scene row {:?}",
                row.name
            ));
        }
        *target_translation = translation;
        *target_visible = visible;
        bindings.push(HierarchyBinding {
            row: row.name.clone(),
            parent,
            translation,
            visible,
        });
    }
    Ok(bindings)
}

fn bind_materials(
    description: &AgePackageDescription,
    component: &AgePackageComponent,
    guest: &dyn StaticReads,
    document: &mut Document,
) -> Result<Vec<MaterialBinding>, String> {
    let mut targets = Vec::new();
    for row in &component.scene {
        match &row.element {
            AgeSceneElement::Group2d => {}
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
        read_floats(guest, &resource, MATERIAL2D_SCENE_RGBA, &mut rgba)?;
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
