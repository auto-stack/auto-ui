//! A project-scoped immutable asset cache and entity graph. All entity kinds
//! produce the same lit batches. Mutable state belongs to WorldInstance.
use super::{
    import::{self, ImportedModel},
    recipe::{self, Map, Recipe},
    render::BakeCache,
    CompiledScene, SceneInstance, SceneRenderer, SceneStats, Shot,
};
use crate::{
    assets::node_animation::deformation::{DeformPhase, DeformPose},
    render3d::*,
    renderer::device::GpuDevice,
};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    ops::Range,
    path::{Component, Path, PathBuf},
    sync::Arc,
};
mod instance;
mod model_lod;
mod package;
mod pose;
pub use instance::WorldInstance;
use pose::{Hierarchy, Retarget};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetType {
    Procedural,
    Model,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    source: String,
    base: Option<String>,
    lod: Option<model_lod::Detail>,
    #[serde(rename = "type")]
    kind: Option<AssetType>,
    seed: Option<u32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Socket {
    entity: String,
    bone: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Transfer {
    source: String,
    bones: Map<String>,
    #[serde(default = "one")]
    weight: f32,
}
fn one() -> f32 {
    1.
}
fn ones() -> [f32; 3] {
    [1.; 3]
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entity {
    id: String,
    asset: Reference,
    #[serde(default)]
    position: [f32; 3],
    #[serde(default)]
    rotation: [f32; 3],
    #[serde(default = "ones")]
    scale: [f32; 3],
    #[serde(default = "ones")]
    tint: [f32; 3],
    clip: Option<String>,
    rig: Option<String>,
    #[serde(default)]
    phase: f32,
    #[serde(default = "one")]
    speed: f32,
    attach: Option<Socket>,
    retarget: Option<Transfer>,
    material: Option<String>,
    #[serde(default)]
    keep_color_maps: bool,
    #[serde(default)]
    overrides: Map<String>,
    #[serde(default)]
    joint_rotations: Map<[f32; 3]>,
}
fn joint_delta(degrees: [f32; 3]) -> Result<Quat, String> {
    if degrees.iter().any(|v| !(-360.0..=360.0).contains(v)) {
        return Err("joint rotations require finite XYZ degrees in -360..360".into());
    }
    let [x, y, z] = degrees.map(f32::to_radians);
    Ok(Quat::from_euler(EulerRot::XYZ, x, y, z))
}
impl Entity {
    fn local(&self) -> Result<Mat4, String> {
        if !self
            .position
            .iter()
            .chain(&self.rotation)
            .all(|x| x.abs() <= 1e5)
            || !self.scale.iter().all(|s| (0.00001..=10000.).contains(s))
            || !self.tint.iter().all(|s| (0.0..=4.).contains(s))
            || !(0.0..=86400.).contains(&self.phase)
            || !(0.0..=100.).contains(&self.speed)
        {
            return Err(format!(
                "{}: invalid transform, tint or playback parameters",
                self.id
            ));
        }
        let [x, y, z] = self.rotation.map(f32::to_radians);
        Ok(Mat4::from_scale_rotation_translation(
            self.scale.into(),
            Quat::from_euler(EulerRot::XYZ, x, y, z),
            self.position.into(),
        ))
    }
}
enum Asset {
    Recipe(CompiledScene),
    Model(Box<ImportedModel>),
}
impl Asset {
    fn kind(&self) -> AssetType {
        match self {
            Self::Recipe(_) => AssetType::Procedural,
            Self::Model(_) => AssetType::Model,
        }
    }
    fn slots(&self) -> Vec<&str> {
        match self {
            Self::Recipe(scene) => scene
                .0
                .layout
                .groups
                .iter()
                .flat_map(|((_, m, _), v)| {
                    std::iter::repeat_n(m.as_str(), v.len().div_ceil(MAX_INSTANCED_BATCH))
                })
                .collect(),
            Self::Model(model) => model
                .nodes
                .iter()
                .flat_map(|n| n.primitives.iter())
                .map(|&i| model.model.meshes[i].material.name.as_str())
                .collect(),
        }
    }
}
struct Plan {
    entity: Entity,
    asset: usize,
    lod: Option<Arc<ImportedModel>>,
    local: Mat4,
    hierarchy: Hierarchy,
    parent: Option<(usize, Option<usize>)>,
    transfer: Option<Retarget>,
    offsets: std::collections::BTreeMap<usize, Quat>,
}
struct MaterialPlan {
    item: InstancedLitItem,
    spec: Option<ProceduralPbrSpec>,
    wet: bool,
}
struct Project {
    recipe: Recipe,
    subjects: Map<Vec<String>>,
    assets: Vec<Asset>,
    entities: Vec<Plan>,
    ids: Map<usize>,
    materials: Map<MaterialPlan>,
    stats: WorldStats,
    files: package::Bundle,
}
#[derive(Clone)]
pub struct World(Arc<Project>);

#[derive(Serialize, Default)]
pub struct WorldStats {
    #[serde(flatten)]
    pub scene: SceneStats,
    pub entities: usize,
    pub unique_assets: usize,
    pub cache_hits: usize,
    pub procedural_entities: usize,
    pub model_entities: usize,
    pub attachments: usize,
    pub retargets: usize,
    pub material_overrides: usize,
    pub model_texture_bytes: u64,
    pub motion_libraries: usize,
    pub motion_clips: usize,
    pub motion_bytes: usize,
    pub motion_cpu_bytes: usize,
    pub sources: Map<AssetType>,
    pub clips: Map<Vec<String>>,
    pub joints: Map<Vec<String>>,
}
fn relative(root: &Path, source: &str) -> Result<PathBuf, String> {
    if source.is_empty()
        || source.len() > 260
        || source.contains(['\\', ':'])
        || source
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
        || !Path::new(source)
            .components()
            .all(|p| matches!(p, Component::Normal(_)))
    {
        return Err(format!("expected project-relative path: {source}"));
    }
    let path = root.join(source);
    let canonical = path.canonicalize().map_err(|e| format!("{source}: {e}"))?;
    if !canonical.starts_with(root) || !canonical.is_file() {
        return Err(format!("asset outside project: {source}"));
    }
    Ok(path)
}
impl World {
    /// Accept a world manifest, recipe, standalone glTF/GLB/AF9 or paired .agemotion.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path
            .as_ref()
            .canonicalize()
            .map_err(|e| format!("{}: {e}", path.as_ref().display()))?;
        let root = path.parent().ok_or("missing project root")?;
        let name = path
            .file_name()
            .and_then(|p| p.to_str())
            .ok_or("invalid project name")?;
        let direct = is_model(name);
        let mut doc = if direct {
            json!({"version":1,"entities":[{"id":"model","asset":{"source":name}}]})
        } else {
            recipe::load_scoped(root, &path)?
        };
        let single = doc.get("entities").is_none();
        let mut files = package::Bundle::new(root);
        let mut assets = Vec::new();
        let mut cache = std::collections::BTreeMap::new();
        let mut lod_cache = model_lod::Cache::new();
        let mut identities = Map::new();
        let mut doc_entities: Vec<Entity>;
        if single {
            let scene = CompiledScene::compile(doc.clone())?;
            files.add(name, scene.packed().to_vec())?;
            doc_entities =
                vec![
                    serde_json::from_value(json!({"id":"scene","asset":{"source":name}})).unwrap(),
                ];
            assets.push(Asset::Recipe(scene));
        } else {
            if doc.get("root").is_some()
                || doc.get("modules").is_some()
                || doc.get("rigs").is_some()
                || doc.get("meshes").is_some()
            {
                return Err("put procedural definitions in referenced recipes".into());
            }
            files.add(
                "entities.age3d.json",
                serde_json::to_vec(&doc).map_err(|e| e.to_string())?,
            )?;
            doc_entities =
                serde_json::from_value(doc.as_object_mut().unwrap().remove("entities").unwrap())
                    .map_err(|e| format!("entities: {e}"))?;
            // Reuse v1's environment, camera, quality and material validation.
            doc["root"] = json!([{}]);
            if doc.get("shots").is_none() {
                doc["shots"] = json!([{"name":"overview","eye":[3,2,5],"target":[0,0.8,0]}]);
            }
        }
        let mut subjects = Map::new();
        if !single {
            for shot in doc
                .get_mut("shots")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                if let Some(list) = shot.as_object_mut().and_then(|o| o.remove("subjects")) {
                    let ids: Vec<String> =
                        serde_json::from_value(list).map_err(|e| format!("shot subjects: {e}"))?;
                    if ids.is_empty()
                        || ids.len() > 16
                        || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
                    {
                        return Err("shot subjects require 1..16 distinct entities".into());
                    }
                    subjects.insert(shot["name"].as_str().unwrap_or_default().to_owned(), ids);
                }
            }
        }
        let mut recipe = Recipe::decode(&doc)?;
        recipe
            .environment
            .frame(&recipe.shots[0], [recipe.width, recipe.height])?;
        if doc_entities.is_empty() || doc_entities.len() > 2048 {
            return Err("expected 1..2048 entities".into());
        }
        let mut seen = BTreeSet::new();
        let mut pending = Map::new();
        for e in doc_entities.drain(..) {
            if !recipe::valid_id(&e.id) || !seen.insert(e.id.clone()) {
                return Err(format!("invalid or duplicate entity '{}'", e.id));
            }
            pending.insert(e.id.clone(), e);
        }
        let mut stats = WorldStats::default();
        let mut ids = Map::new();
        let mut entities: Vec<Plan> = Vec::new();
        let mut used = BTreeSet::new();
        let mut specs = Vec::new();
        let mut details = Vec::new();
        // Resolve both attachment and retarget dependencies before their users.
        while !pending.is_empty() {
            let ready = pending
                .iter()
                .find(|(_, e)| {
                    e.attach
                        .as_ref()
                        .is_none_or(|s| ids.contains_key(&s.entity))
                        && e.retarget
                            .as_ref()
                            .is_none_or(|r| ids.contains_key(&r.source))
                })
                .map(|(id, _)| id.clone())
                .ok_or_else(|| {
                    format!(
                        "missing entity or attachment/retarget cycle: {:?}",
                        pending.keys()
                    )
                })?;
            let e = pending.remove(&ready).unwrap();
            let local = e.local()?;
            let reference = &e.asset;
            if let Some(base) = &reference.base {
                if !reference.source.ends_with(".af9") {
                    return Err(format!("{ready}: base requires an AF9 source"));
                }
                relative(root, base)?;
            }
            let key = (reference.source.clone(), reference.seed, reference.base.clone());
            let asset = if single {
                0
            } else if let Some(&i) = cache.get(&key) {
                i
            } else {
                if cache.len() >= 256 {
                    return Err("asset reference limit 256".into());
                }
                let name = &reference.source;
                let path = relative(root, name)?;
                let (candidate, hash) = if super::atom::is_recipe(name) {
                    let mut value = recipe::load_scoped(root, &path)?;
                    let original = CompiledScene::compile(value.clone())?;
                    files.add(name, original.packed().to_vec())?;
                    let scene = if let Some(seed) = reference.seed {
                        value["seed"] = json!(seed);
                        CompiledScene::compile(value)?
                    } else {
                        original
                    };
                    let hash = format!("recipe:{}", scene.stats().sha256);
                    (Asset::Recipe(scene), hash)
                } else if is_model(name) {
                    if reference.seed.is_some() {
                        return Err(format!("{ready}: seed requires a procedural source"));
                    }
                    let model = import::load_with_base(root, name, reference.base.as_deref())
                        .map_err(|e| format!("{name}: {e}"))?;
                    for file in &model.dependencies {
                        files.reference(file)?;
                    }
                    let hash = format!("model:{}", model.model.source_sha256);
                    (Asset::Model(Box::new(model)), hash)
                } else {
                    return Err(format!(
                        "unsupported asset '{name}', expected .age3d.at, .age3d.atom, .age3d.json, .age3d.json5, .glb, .gltf, .af9 or .agemotion"
                    ));
                };
                let i = if let Some(&index) = identities.get(&hash) {
                    index
                } else {
                    let index = assets.len();
                    identities.insert(hash, index);
                    assets.push(candidate);
                    index
                };
                cache.insert(key, i);
                i
            };
            let src = &assets[asset];
            if reference.kind.is_some_and(|k| k != src.kind()) {
                return Err(format!("{ready}: asset type disagrees with extension"));
            }
            let hierarchy =
                Hierarchy::new(src, e.rig.as_deref()).map_err(|x| format!("{ready}: {x}"))?;
            if let Some(clip) = &e.clip {
                hierarchy.check(clip).map_err(|x| format!("{ready}: {x}"))?;
            }
            let mut offsets = std::collections::BTreeMap::new();
            for (name, &degrees) in &e.joint_rotations {
                let index = hierarchy.index(name).map_err(|e| format!("{ready}: {e}"))?;
                offsets.insert(
                    index,
                    joint_delta(degrees).map_err(|e| format!("{ready}.{name}: {e}"))?,
                );
            }
            let parent = if let Some(socket) = &e.attach {
                let k: usize = ids[&socket.entity];
                let bone = socket
                    .bone
                    .as_deref()
                    .map(|b| entities[k].hierarchy.index(b))
                    .transpose()?;
                stats.attachments += 1;
                Some((k, bone))
            } else {
                None
            };
            let transfer = if let Some(t) = &e.retarget {
                let k: usize = ids[&t.source];
                stats.retargets += 1;
                Some(Retarget::new(t, k, &entities[k].hierarchy, &hierarchy)?)
            } else {
                None
            };
            let slots = src.slots();
            if e.keep_color_maps && e.material.is_none() && e.overrides.is_empty() {
                return Err(format!(
                    "{ready}: keep_color_maps requires a material override"
                ));
            }
            for slot in e.overrides.keys() {
                if !slots.contains(&slot.as_str()) {
                    return Err(format!("{ready}: unknown material slot {slot}"));
                }
            }
            for m in e.material.iter().chain(e.overrides.values()) {
                if single || !recipe.materials.contains_key(m) {
                    return Err(format!("{ready}: missing material {m}"));
                }
                used.insert(m.clone());
                stats.material_overrides += 1;
            }
            let lod = reference.lod.as_ref().map(|spec| {
                model_lod::load(src, spec, root, &mut files, &mut lod_cache, &mut stats)
                    .map_err(|e| format!("{ready}: {e}"))
            }).transpose()?;
            let first = !entities.iter().any(|plan| plan.asset == asset);
            stats.add(src, first, &mut specs, &mut details)?;
            stats.sources.insert(ready.clone(), src.kind());
            stats.clips.insert(ready.clone(), hierarchy.clips.clone());
            stats.joints.insert(ready.clone(), hierarchy.names.clone());
            ids.insert(ready, entities.len());
            entities.push(Plan {
                entity: e,
                asset,
                lod,
                local,
                hierarchy,
                parent,
                transfer,
                offsets,
            });
        }
        for subject in subjects.values().flatten() {
            if !ids.contains_key(subject) {
                return Err(format!("unknown QA subject '{subject}'"));
            }
        }
        let mut materials = Map::new();
        for (key, m) in std::mem::take(&mut recipe.materials) {
            let item = m.item()?;
            let spec = m.bake(recipe.seed)?;
            if !used.contains(&key) {
                continue;
            }
            if let Some(s) = &spec {
                stats.bake(s, &mut specs)?;
            }
            materials.insert(
                key,
                MaterialPlan {
                    item,
                    spec,
                    wet: m.wet,
                },
            );
        }
        stats.scene.materials += materials.len();
        stats.unique_assets = assets.len();
        stats.entities = entities.len();
        stats.cache_hits = entities.len() - assets.len();
        (stats.scene.packed_bytes, stats.scene.sha256) = files.identity()?;
        if single {
            if let Asset::Recipe(s) = &assets[0] {
                stats.scene.sha256 = s.stats().sha256.clone();
            }
        }
        Ok(Self(Arc::new(Project {
            recipe,
            subjects,
            assets,
            entities,
            ids,
            materials,
            stats,
            files,
        })))
    }
    pub fn stats(&self) -> &WorldStats {
        &self.0.stats
    }
    pub fn size(&self) -> [u32; 2] {
        [self.0.recipe.width, self.0.recipe.height]
    }
    pub fn shots(&self) -> &[Shot] {
        &self.0.recipe.shots
    }
    pub fn subjects(&self, shot: &str) -> &[String] {
        self.0
            .subjects
            .get(shot)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    pub fn quality(&self) -> &super::quality::Quality {
        &self.0.recipe.quality
    }
    pub fn renderer(
        &self,
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
    ) -> Result<SceneRenderer<WorldInstance>, String> {
        let mut store = MeshStore::default();
        let instance = self.instantiate(gpu, &mut store)?;
        let pipeline = MeshPipeline::new_scene(gpu, format).map_err(|e| e.to_string())?;
        Ok(SceneRenderer {
            instance,
            store,
            pipeline,
        })
    }
}

fn is_model(name: &str) -> bool {
    name.ends_with(".glb") || name.ends_with(".gltf") || name.ends_with(".agemotion") || name.ends_with(".af9")
}

impl WorldStats {
    fn bake(
        &mut self,
        spec: &ProceduralPbrSpec,
        specs: &mut Vec<ProceduralPbrSpec>,
    ) -> Result<(), String> {
        if !specs.contains(spec) {
            specs.push(spec.clone());
            self.scene.pbr_sets += 1;
            self.scene.estimated_pbr_bytes += (u64::from(spec.size).pow(2) * 4 - 1) * 4;
        }
        if self.scene.estimated_pbr_bytes > 256 * 1024 * 1024 {
            return Err("world PBR set budget exceeds 256 MiB".into());
        }
        Ok(())
    }
    fn add(
        &mut self,
        asset: &Asset,
        first: bool,
        specs: &mut Vec<ProceduralPbrSpec>,
        details: &mut Vec<super::human::complexion::SurfaceSpec>,
    ) -> Result<(), String> {
        match asset {
            Asset::Recipe(s) => {
                self.procedural_entities += 1;
                if first {
                    for spec in &s.0.details {
                        if !details.contains(spec) {
                            details.push(*spec);
                            self.scene.pbr_sets += 1;
                            self.scene.estimated_pbr_bytes +=
                                (u64::from(spec.skin.size).pow(2) * 4 - 1) * 4;
                        }
                    }
                    if self.scene.estimated_pbr_bytes > 256 * 1024 * 1024 {
                        return Err("world PBR set budget exceeds 256 MiB".into());
                    }
                    for spec in &s.0.bakes {
                        self.bake(spec, specs)?;
                    }
                }
                let a = s.stats();
                let b = &mut self.scene;
                b.instances += a.instances;
                b.batches += a.batches;
                b.instanced_triangles += a.instanced_triangles;
                b.skeletons += a.skeletons;
                b.bones += a.bones;
                b.animated_instances += a.animated_instances;
                b.skinned_draws += a.skinned_draws;
                if first {
                    b.meshes += a.meshes;
                    b.materials += a.materials;
                    b.unique_triangles += a.unique_triangles;
                    b.unique_skins += a.unique_skins;
                    b.skin_vertices += a.skin_vertices;
                    b.lod_vertices += a.lod_vertices;
                    b.lod_triangles += a.lod_triangles;
                    b.mixed_vertices += a.mixed_vertices;
                }
            }
            Asset::Model(a) => {
                self.model_entities += 1;
                let s = &mut self.scene;
                if first {
                    if let Some(m) = &a.motion {
                        self.motion_libraries += 1;
                        self.motion_clips += m.actions.len();
                        self.motion_bytes += m.bytes;
                        self.motion_cpu_bytes += m.cpu_bytes;
                        if self.motion_cpu_bytes > 64 << 20 || self.motion_clips > 4096 {
                            return Err(
                                "world motion libraries exceed 64 MiB decoded or 4096 actions"
                                    .into(),
                            );
                        }
                    }
                    self.model_texture_bytes += a.texture_bytes;
                    s.meshes += a.model.meshes.len();
                    s.materials += a
                        .model
                        .meshes
                        .iter()
                        .map(|m| &m.material.name)
                        .collect::<BTreeSet<_>>()
                        .len();
                    s.unique_triangles += a
                        .model
                        .meshes
                        .iter()
                        .map(|m| m.indices.len() / 3)
                        .sum::<usize>();
                    for m in &a.geometry.meshes {
                        for p in m.primitives.iter().flatten() {
                            if let Some(v) = &p.influences {
                                s.skin_vertices += v.len();
                                s.unique_skins += 1;
                                s.mixed_vertices += v
                                    .iter()
                                    .filter(|w| w.weights.iter().filter(|&&k| k > 1e-4).count() > 1)
                                    .count();
                            }
                        }
                    }
                }
                s.skeletons += a.geometry.skins.len();
                s.bones += a
                    .geometry
                    .skins
                    .iter()
                    .map(|s| s.joints.len())
                    .sum::<usize>();
                for (i, node) in a.nodes.iter().enumerate() {
                    for &j in &node.primitives {
                        s.instances += 1;
                        s.batches += 1;
                        s.instanced_triangles += a.model.meshes[j].indices.len() / 3;
                        if a.geometry.nodes[i].skin.is_some() {
                            s.skinned_draws += 1;
                        }
                        if a.clip_names().next().is_some() {
                            s.animated_instances += 1;
                        }
                    }
                }
            }
        }
        let s = &self.scene;
        if s.instances > MAX_SURFACE_INSTANCES
            || s.batches > 2048
            || s.bones > 16384
            || s.instanced_triangles > 12_000_000
            || s.unique_triangles + s.lod_triangles > 3_000_000
            || s.skin_vertices + s.lod_vertices > 1_000_000
            || self.model_texture_bytes > 256 * 1024 * 1024
        {
            return Err("world exceeds geometry, batch, skeleton or texture budget".into());
        }
        Ok(())
    }
}
