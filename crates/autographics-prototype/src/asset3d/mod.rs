//! AGE's recipe compiler and runtime for seeded procedural 3D assets.
//!
//! Load static Auto/Atom or JSON assets (or a packed byte slice) on the CPU. Upload once
//! per device, then update rigid transforms and skin palettes at animation time.
pub mod atom;
pub mod binding;
pub mod figures;
pub mod geodesic;
pub mod geometry;
pub mod human;
pub mod import;
pub mod lod;
pub mod mesh_audit;
pub mod motion_budget;
pub mod quality;
mod recipe;
mod render;
pub mod retopo;
pub mod rig;
pub mod rig_glb;
pub mod templates;
pub mod topology;
pub mod world;
pub use recipe::Shot;
pub use render::{FrameSource, SceneInstance, SceneRenderer};

use crate::{
    assets::ModelData,
    render3d::{InstancedLitItem, ProceduralPbrSpec, MAX_INSTANCED_BATCH, MAX_SURFACE_INSTANCES},
};
use binding::{SkinBinding, SkinMode};
use glam::Mat4;
use recipe::{Map, Node, Recipe};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, path::Path, sync::Arc};

#[derive(Default, Debug, Serialize)]
pub struct SceneStats {
    pub packed_bytes: usize,
    pub sha256: String,
    pub meshes: usize,
    pub materials: usize,
    pub pbr_sets: usize,
    /// Three RGBA8 maps including full mip chains. Excludes bake intermediates.
    pub estimated_pbr_bytes: u64,
    pub instances: usize,
    pub batches: usize,
    pub unique_triangles: usize,
    pub instanced_triangles: usize,
    pub skeletons: usize,
    pub bones: usize,
    pub animated_instances: usize,
    pub skinned_draws: usize,
    pub unique_skins: usize,
    pub skin_vertices: usize,
    /// Additional resident geometry beyond the full resolution model.
    pub lod_vertices: usize,
    pub lod_triangles: usize,
    pub mixed_vertices: usize,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub garment_fits: std::collections::BTreeMap<String, human::base::garment::Fit>,
}

#[derive(Clone, Copy)]
struct Attachment {
    bone: Option<(usize, usize)>, // (skeleton instance, bone index)
    local: Mat4,
}
impl Attachment {
    fn resolve(&self, poses: &[Vec<Mat4>]) -> Mat4 {
        self.bone
            .map_or(self.local, |(s, b)| poses[s][b] * self.local)
    }
}
struct Skeleton {
    root: Attachment,
    rig: String,
    clip: String,
    phase: f32,
}

struct SkinPart {
    skeleton: usize,
    mesh_to_rig: Mat4,
    mode: SkinMode,
}

#[derive(Default)]
struct Layout {
    skeletons: Vec<Skeleton>,
    skins: Vec<SkinPart>,
    // Stable order lets the runtime keep references to dynamic rows.
    groups: MapByPair,
    modules: BTreeSet<String>,
    used_meshes: BTreeSet<String>,
    expanded: usize,
    stats: SceneStats,
}
// A GPU deformation draw carries one palette. Independently animated copies
// get separate draws, but share mesh, weights and material storage.
type MapByPair = std::collections::BTreeMap<(String, String, Option<usize>), Vec<Attachment>>;

struct Data {
    recipe: Recipe,
    layout: Layout,
    models: Map<ModelData>,
    bakes: Vec<ProceduralPbrSpec>,
    materials: Map<(InstancedLitItem, Option<usize>)>,
    bindings: Vec<Arc<SkinBinding>>,
    humans: Map<human::Profile>,
    secondary: Map<human::Secondary>,
    details: Vec<human::complexion::SurfaceSpec>,
    levels: Vec<Arc<Vec<lod::Level>>>,
    packed: Vec<u8>,
}

/// An immutable, validated plan. Clones share CPU geometry and clip data.
#[derive(Clone)]
pub struct CompiledScene(Arc<Data>);

impl CompiledScene {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        Self::compile(recipe::load(path.as_ref())?)
    }
    pub fn from_slice(bytes: &[u8]) -> Result<Self, String> {
        Self::compile(recipe::parse(bytes)?)
    }
    pub fn stats(&self) -> &SceneStats {
        &self.0.layout.stats
    }
    pub fn shots(&self) -> &[Shot] {
        &self.0.recipe.shots
    }
    pub fn size(&self) -> [u32; 2] {
        [self.0.recipe.width, self.0.recipe.height]
    }
    pub fn quality(&self) -> &quality::Quality {
        &self.0.recipe.quality
    }
    /// Compact JSON, with library references resolved and unused definitions dropped.
    pub fn packed(&self) -> &[u8] {
        &self.0.packed
    }

    /// Fitted skeletons are exposed so authors can inspect joint placements.
    pub fn rigs(&self) -> &std::collections::BTreeMap<String, rig::Rig> {
        &self.0.recipe.rigs
    }

    pub fn skin_binding(&self, draw: usize) -> Option<&SkinBinding> {
        self.0.bindings.get(draw).map(Arc::as_ref)
    }

    fn compile(mut doc: serde_json::Value) -> Result<Self, String> {
        let mut r = Recipe::decode(&doc)?;
        r.environment.frame(&r.shots[0], [r.width, r.height])?;
        let mut models = Map::new();
        let mut hints = Map::new();
        let mut profiles = Map::new();
        let mut humans = Map::new();
        let mut secondary = Map::new();
        let mut ids = Map::new();
        let mut triangles = 0usize;
        let mut garment_fits = std::collections::BTreeMap::new();
        for (name, g) in &r.meshes {
            let (model, regions) = if let Some(profile) = g.human_profile() {
                let built = human::build(profile).map_err(|e| format!("meshes.{name}: {e}"))?;
                if let Some(fit) = built.garment_fit {
                    garment_fits.insert(name.clone(), fit);
                }
                humans.insert(
                    built.model.source_sha256.clone(),
                    profile.resolve_identity()?,
                );
                secondary
                    .entry(built.model.source_sha256.clone())
                    .or_insert(built.secondary);
                profiles
                    .entry(built.model.source_sha256.clone())
                    .or_insert(built.skin);
                (built.model, Some(built.hints))
            } else {
                g.generate().map_err(|e| format!("meshes.{name}: {e}"))?
            };
            let key = model.source_sha256.clone();
            ids.insert(name.clone(), key.clone());
            if !models.contains_key(&key) {
                if let Some(regions) = regions {
                    hints.insert(key.clone(), regions);
                }
                triangles += model.meshes[0].indices.len() / 3;
                if triangles > 1_000_000 {
                    return Err("mesh library exceeds 1M unique triangles".into());
                }
                models.insert(key, model);
            }
        }
        let fit_sources = r.resolve_rigs(&doc, &ids, &models, &hints)?;
        validate_graph(&r)?;
        let mut layout = Layout::default();
        let mut state = r.seed;
        let mut random = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as f32 / 8388608. - 1.
        };
        layout.expand(
            &r,
            &ids,
            &r.root,
            Attachment {
                bone: None,
                local: Mat4::IDENTITY,
            },
            None,
            0.,
            &mut random,
        )?;
        for s in &layout.skeletons {
            if let Some(mesh) = fit_sources.get(&s.rig) {
                layout.used_meshes.insert(mesh.clone());
            }
        }
        let used_materials: BTreeSet<_> =
            layout.groups.keys().map(|(_, m, _)| m.as_str()).collect();
        let mut materials = Map::new();
        let mut bakes = Vec::new();
        let stats = &mut layout.stats;
        garment_fits.retain(|id, _| layout.used_meshes.contains(id));
        stats.garment_fits = garment_fits;
        for (name, m) in &r.materials {
            let spec = m
                .bake(r.seed)
                .map_err(|e| format!("materials.{name}: {e}"))?;
            let item = m.item().map_err(|e| format!("materials.{name}: {e}"))?;
            if !used_materials.contains(name.as_str()) {
                continue;
            }
            let bake = spec.map(|s| {
                if let Some(index) = bakes.iter().position(|v| *v == s) {
                    return index;
                }
                let pixels = (u64::from(s.size).pow(2) * 4 - 1) / 3;
                stats.estimated_pbr_bytes += pixels * 12;
                bakes.push(s);
                bakes.len() - 1
            });
            materials.insert(name.clone(), (item, bake));
        }
        let mut details = Vec::new();
        for (mesh, mat, skin) in layout.groups.keys() {
            let Some(p) = humans.get(mesh) else { continue };
            if skin.is_none()
                && (p.expressions.is_some()
                    || p.cloth.is_some()
                    || p.dynamics.is_some()
                    || p.lod.is_some()
                    || p.portrait.is_some()
                    || p.native_face
                    || p.anatomy.is_some())
            {
                return Err("human expressions and lod require a skinned draw".into());
            }
            if let Some(spec) = p.surface() {
                let material = &r.materials[mat];
                if materials[mat].1.is_some()
                    || material.uv.unwrap_or([1.; 2]) != [1.; 2]
                    || material.triplanar.unwrap_or(0.) != 0.
                {
                    return Err(format!("materials.{mat}: skin_detail requires original UVs and no overlapping texture preset"));
                }
                if !details.contains(&spec) {
                    stats.estimated_pbr_bytes += (u64::from(spec.skin.size).pow(2) * 4 - 1) * 4;
                    details.push(spec);
                }
            }
        }
        if stats.estimated_pbr_bytes > 256 * 1024 * 1024 {
            return Err("PBR set budget exceeds 256 MiB including mips".into());
        }
        let used_ids: BTreeSet<_> = layout.groups.keys().map(|(id, _, _)| id).collect();
        models.retain(|id, _| used_ids.contains(id));
        stats.meshes = models.len();
        stats.unique_triangles = models.values().map(|m| m.meshes[0].indices.len() / 3).sum();
        stats.skeletons = layout.skeletons.len();
        stats.materials = materials.len();
        stats.pbr_sets = bakes.len() + details.len();
        for ((id, _, _), items) in &layout.groups {
            stats.instanced_triangles += items.len() * (models[id].meshes[0].indices.len() / 3);
            stats.batches += items.len().div_ceil(MAX_INSTANCED_BATCH);
        }
        if stats.instanced_triangles > 12_000_000 || stats.batches > 2048 {
            return Err("expanded scene exceeds 12M triangles or 2048 batches".into());
        }
        let mut bindings = vec![None; layout.skins.len()];
        let mut levels = vec![Arc::new(Vec::new()); layout.skins.len()];
        let mut cache = std::collections::BTreeMap::new();
        for (mesh, _, skin) in layout.groups.keys() {
            let Some(index) = skin else { continue };
            let part = &layout.skins[*index];
            let rig = &layout.skeletons[part.skeleton].rig;
            let key = (
                mesh,
                rig,
                part.mode,
                part.mesh_to_rig.to_cols_array().map(f32::to_bits),
            );
            let entry = match cache.entry(key) {
                std::collections::btree_map::Entry::Occupied(slot) => slot.into_mut(),
                std::collections::btree_map::Entry::Vacant(slot) => {
                    let m = &models[mesh].meshes[0];
                    stats.skin_vertices += m.positions.len();
                    if stats.skin_vertices > 1_000_000 {
                        return Err("skin vertex budget exceeds 1M".into());
                    }
                    let positions = m
                        .positions
                        .iter()
                        .map(|&v| part.mesh_to_rig.transform_point3(v.into()).to_array())
                        .collect::<Vec<_>>();
                    let regions = hints
                        .get(mesh)
                        // A manual rig may have its own naming scheme. Only apply
                        // built-in labels to rigs that implement the full contract.
                        .filter(|h| {
                            matches!(
                                part.mode,
                                SkinMode::Auto | SkinMode::Geodesic | SkinMode::VoxelGeodesic
                            ) && h
                                .regions
                                .iter()
                                .flat_map(|r| &r.bones)
                                .all(|joint| r.rigs[rig].bone_index(joint).is_some())
                        })
                        .map_or(&[][..], |h| h.regions.as_slice());
                    let mut binding = if let Some(profile) =
                        profiles.get(mesh).filter(|_| part.mode == SkinMode::Auto)
                    {
                        profile.bind(&r.rigs[rig])
                    } else {
                        SkinBinding::bind_regions(
                            &r.rigs[rig],
                            &positions,
                            &m.indices,
                            part.mode,
                            regions,
                        )
                    }
                    .map_err(|e| format!("rigs.{rig}: {e}"))?;
                    if part.mode != SkinMode::Auto {
                        if let Some(profile) = profiles.get(mesh) {
                            profile.attach(&mut binding);
                        }
                    }
                    let lods = match humans.get(mesh).and_then(|p| p.lod) {
                        Some(lod) => lod::build(&models[mesh], &binding.geometry, lod)?,
                        None => vec![],
                    };
                    for level in &lods {
                        stats.lod_vertices += level.geometry.vertex_count;
                        stats.lod_triangles += level.model.meshes[0].indices.len() / 3;
                    }
                    if stats.skin_vertices + stats.lod_vertices > 1_000_000 {
                        return Err("skin vertex budget including LODs exceeds 1M".into());
                    }
                    stats.mixed_vertices += binding.mixed_vertices;
                    slot.insert((Arc::new(binding), Arc::new(lods)))
                }
            };
            bindings[*index] = Some(Arc::clone(&entry.0));
            levels[*index] = Arc::clone(&entry.1);
        }
        stats.skinned_draws = bindings.len();
        stats.unique_skins = cache.len();
        let bindings = bindings
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or("missing skin binding")?;
        // Preserve author-specified defaults and names in compact output.
        for key in ["meshes", "materials", "modules", "rigs"] {
            if let Some(map) = doc.get_mut(key).and_then(|v| v.as_object_mut()) {
                map.retain(|id, _| match key {
                    "meshes" => layout.used_meshes.contains(id),
                    "materials" => materials.contains_key(id),
                    "modules" => layout.modules.contains(id),
                    _ => layout.skeletons.iter().any(|s| s.rig == *id),
                });
            }
        }
        let packed = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
        stats.packed_bytes = packed.len();
        stats.sha256 = format!("{:x}", Sha256::digest(&packed));
        if stats.packed_bytes > 2 * 1024 * 1024 {
            return Err("packed recipe exceeds 2 MiB".into());
        }
        let data = Data {
            recipe: r,
            layout,
            models,
            bakes,
            materials,
            bindings,
            levels,
            humans,
            secondary,
            details,
            packed,
        };
        // Exercise every requested pose before allocating any GPU resources.
        for shot in &data.recipe.shots {
            data.poses(shot.time, &Map::new())?;
        }
        Ok(Self(Arc::new(data)))
    }
}

fn validate_graph(r: &Recipe) -> Result<(), String> {
    for (id, rig) in &r.rigs {
        rig.validate().map_err(|e| format!("rigs.{id}: {e}"))?;
    }
    for (id, module) in &r.modules {
        if module.parts.is_empty() {
            return Err(format!("modules.{id}.parts is empty"));
        }
        let parent = module
            .rig
            .as_ref()
            .map(|n| {
                r.rigs
                    .get(n)
                    .ok_or_else(|| format!("modules.{id}: unknown rig '{n}'"))
            })
            .transpose()?;
        if let Some(clip) = &module.clip {
            parent
                .ok_or_else(|| format!("modules.{id}: clip needs a rig"))?
                .check_clip(clip)
                .map_err(|e| format!("modules.{id}: {e}"))?;
        }
        for (i, node) in module.parts.iter().enumerate() {
            node.validate(r, parent)
                .map_err(|e| format!("modules.{id}.parts[{i}]: {e}"))?;
        }
    }
    for (i, node) in r.root.iter().enumerate() {
        node.validate(r, None)
            .map_err(|e| format!("root[{i}]: {e}"))?;
    }
    // Compute the longest path once, including unused library modules.
    fn depth(
        id: &str,
        r: &Recipe,
        memo: &mut Map<usize>,
        stack: &mut BTreeSet<String>,
    ) -> Result<usize, String> {
        if let Some(d) = memo.get(id) {
            return Ok(*d);
        }
        if !stack.insert(id.to_string()) {
            return Err(format!("module cycle at '{id}'"));
        }
        if stack.len() > 24 {
            return Err("module depth exceeds 24".into());
        }
        let mut d = 1;
        for node in &r.modules[id].parts {
            if let Some(n) = &node.module {
                d = d.max(depth(n, r, memo, stack)? + 1);
            }
        }
        if d > 24 {
            return Err("module depth exceeds 24".into());
        }
        stack.remove(id);
        memo.insert(id.to_string(), d);
        Ok(d)
    }
    let mut memo = Map::new();
    for id in r.modules.keys() {
        depth(id, r, &mut memo, &mut BTreeSet::new())?;
    }
    Ok(())
}

impl Layout {
    #[allow(clippy::too_many_arguments)]
    fn expand(
        &mut self,
        r: &Recipe,
        ids: &Map<String>,
        nodes: &[Node],
        parent: Attachment,
        skeleton: Option<usize>,
        phase: f32,
        random: &mut impl FnMut() -> f32,
    ) -> Result<(), String> {
        for node in nodes {
            for i in 0..node.repeat.as_ref().map_or(1, |p| p.count) {
                self.expanded += 1;
                if self.expanded > 131072 {
                    return Err("expanded node budget exceeds 131072".into());
                }
                let (local, dt) = node.local(i, random);
                let transform = if let Some(name) = &node.bone {
                    let s = skeleton.ok_or("bone outside its rig")?;
                    let b = r.rigs[&self.skeletons[s].rig]
                        .bone_index(name)
                        .ok_or("unknown bone")?;
                    Attachment {
                        bone: Some((s, b)),
                        local,
                    }
                } else {
                    Attachment {
                        bone: parent.bone,
                        local: parent.local * local,
                    }
                };
                let det = transform.local.determinant();
                if !transform.local.is_finite() || !det.is_finite() || det <= 0. {
                    return Err("singular or non-finite node transform".into());
                }
                if let Some(id) = &node.module {
                    let module = &r.modules[id];
                    self.modules.insert(id.clone());
                    let child = if let Some(rig) = &module.rig {
                        self.stats.bones += r.rigs[rig].bone_count();
                        if self.stats.bones > 16384 {
                            return Err("expanded bone budget exceeds 16384".into());
                        }
                        self.skeletons.push(Skeleton {
                            root: transform,
                            rig: rig.clone(),
                            clip: node
                                .clip
                                .as_ref()
                                .or(module.clip.as_ref())
                                .cloned()
                                .unwrap_or_default(),
                            phase: phase + dt,
                        });
                        Some(self.skeletons.len() - 1)
                    } else {
                        None
                    };
                    self.expand(r, ids, &module.parts, transform, child, phase + dt, random)?;
                } else if let (Some(mesh), Some(material)) = (&node.mesh, &node.material) {
                    self.stats.instances += 1;
                    self.stats.animated_instances +=
                        usize::from(transform.bone.is_some() || node.skin.is_some());
                    if self.stats.instances > MAX_SURFACE_INSTANCES {
                        return Err("instance budget exceeds 65536".into());
                    }
                    self.used_meshes.insert(mesh.clone());
                    let skin = if let Some(mode) = node.skin {
                        let index = self.skins.len();
                        if index >= 2048 {
                            return Err("skin batch budget exceeds 2048".into());
                        }
                        self.skins.push(SkinPart {
                            skeleton: skeleton.ok_or("skin outside rig")?,
                            mesh_to_rig: local,
                            mode,
                        });
                        Some(index)
                    } else {
                        None
                    };
                    self.groups
                        .entry((ids[mesh].clone(), material.clone(), skin))
                        .or_default()
                        .push(transform);
                }
            }
        }
        Ok(())
    }
}

impl Data {
    fn poses(&self, time: f32, overrides: &Map<String>) -> Result<Vec<Vec<Mat4>>, String> {
        self.poses_with(time, overrides, None)
    }

    fn poses_with(
        &self,
        time: f32,
        overrides: &Map<String>,
        primary: Option<(usize, &[Mat4])>,
    ) -> Result<Vec<Vec<Mat4>>, String> {
        if !time.is_finite() {
            return Err("non-finite sample time".into());
        }
        let mut poses = Vec::with_capacity(self.layout.skeletons.len());
        for s in &self.layout.skeletons {
            let base = s.root.resolve(&poses);
            let clip = overrides.get(&s.rig).unwrap_or(&s.clip);
            let mut pose = match primary {
                Some((index, matrices)) if index == poses.len() => matrices.to_vec(),
                _ => self.recipe.rigs[&s.rig].sample(clip, time + s.phase)?,
            };
            for mat in &mut pose {
                *mat = base * *mat;
                if !mat.is_finite() {
                    return Err(format!("rig {} generated an invalid transform", s.rig));
                }
            }
            poses.push(pose);
        }
        Ok(poses)
    }
}
