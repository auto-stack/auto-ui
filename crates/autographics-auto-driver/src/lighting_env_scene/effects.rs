//! Resident billboard and deformable model state shared by the player and window.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ace_av::age_package::{
    DeformModel, EffectsCommand, ExecLimits, InteractionEventSession, ObservedEffectsScene,
    ObservedInteractionModel3d, ParticleBlending, ParticleBurstBinding, ParticleBurstEvent,
    ParticleShape,
};
use ace_core::source::age_package::w2::SceneEventArg;
use ace_core::source::age_resources::CAP_AGE3D_PARTICLES_SKINNING;
use agp::assets::glb::MAX_MORPH_TARGETS;
use agp::assets::node_animation::deformation::{DeformPhase, DeformPose};
use agp::assets::textured::AlphaModeDef;
use agp::assets::ModelData;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::physics3d::{PhysicsEvent, PhysicsEventKind};
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::lighting_env::{
    BlendMode, InstancedLitBatch, InstancedLitItem, MaterialMaps,
};
use agp::render3d::particles::{EmitShape, EmitterSpec, ParticleBlend, ParticleEmitter};
use agp::render3d::skinning::DeformDraw;
use agp::render3d::{generate_primitive, PrimitiveKind, PrimitiveSpec};
use glam::{EulerRot, Mat4, Quat, Vec3, Vec4};
use serde::Serialize;

use super::{
    extract_model_maps, join, project_interaction, project_material_maps, publish, AgeSession,
    InteractionProfile, LightingEnvSession, PreparedLightingEnv, ProjectedLightingEnv, SceneAsset,
};
use crate::authoring::assets::{MAX_SKINNED_GEOMETRY, MAX_RAW_TOTAL, MAX_SCENE_ASSETS};

type Dispatch<'a> = dyn FnOnce(&InteractionEventSession, &ExecLimits) -> Result<(), String> + 'a;

#[derive(Clone)]
pub(super) struct EffectsProjection {
    pub description: ObservedEffectsScene,
    pub model_rows: Vec<ObservedInteractionModel3d>,
}

#[derive(Clone)]
struct Emitter {
    state: ParticleEmitter,
    maps: MaterialMaps,
    offset: Vec3,
    anchor: EmitterAnchor,
    event_burst: Option<ParticleBurstBinding>,
}

#[derive(Clone)]
enum EmitterAnchor {
    World,
    Camera,
    Visual(String),
}

impl EmitterAnchor {
    fn position(&self, projected: &ProjectedLightingEnv, offset: Vec3) -> Result<Vec3, String> {
        match self {
            Self::World => Ok(offset),
            Self::Camera => Ok(projected.camera_to_world().transform_point3(offset)),
            Self::Visual(name) => projected
                .physics_visuals
                .get(name)
                .and_then(|row| row.mounted_pose(projected))
                .map(|pose| pose.transform_point3(offset))
                .ok_or_else(|| format!("particles.target: unresolved physics visual {name:?}")),
        }
    }
}

struct ModelFile {
    asset: SceneAsset,
    model: Arc<ModelData>,
    maps: Vec<MaterialMaps>,
}

#[derive(Clone)]
struct Model {
    file: Arc<ModelFile>,
    config: DeformModel,
    elapsed: f32,
}

#[derive(Clone)]
pub(super) struct EffectsScene {
    quad: Option<Arc<ModelData>>,
    emitters: BTreeMap<String, Emitter>,
    models: BTreeMap<String, Model>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EffectsWitness {
    pub profile: &'static str,
    pub emitters: BTreeMap<String, EmitterWitness>,
    pub models: BTreeMap<String, ModelWitness>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EmitterWitness {
    pub active_particles: usize,
    pub seed: u64,
    pub samples: Vec<ParticleWitness>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParticleWitness {
    pub id: u64,
    pub position: [f32; 3],
    pub size: f32,
    pub age: f32,
    pub color: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModelWitness {
    pub clip: Option<String>,
    pub blend_to: Option<String>,
    pub blend_weight: f32,
    pub elapsed: f32,
    pub nodes: Vec<NodeWitness>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NodeWitness {
    pub node: usize,
    pub matrix: [f32; 16],
    pub joints: Vec<[f32; 16]>,
    pub morph_weights: Vec<f32>,
}

impl EffectsScene {
    pub(super) fn from_projected(
        projected: &mut ProjectedLightingEnv,
        root: Option<&Path>,
    ) -> Result<Self, String> {
        let description = &projected
            .effect_projection
            .as_ref()
            .ok_or("effects.scene: no checked emitter or deformable model")?
            .description;
        let quad = (!description.emitters.is_empty())
            .then(|| {
                generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_plane()))
                    .map(Arc::new)
                    .map_err(|error| error.to_string())
            })
            .transpose()?;
        let mut emitters = BTreeMap::new();
        for (name, config) in &description.emitters {
            let offset = Vec3::from_array(config.position);
            let anchor = if config.view_space {
                EmitterAnchor::Camera
            } else if let Some(name) = &config.target_node {
                EmitterAnchor::Visual(name.clone())
            } else {
                EmitterAnchor::World
            };
            let shape = match config.shape {
                ParticleShape::Point => EmitShape::Point,
                ParticleShape::Sphere(radius) => EmitShape::Sphere { radius },
                ParticleShape::Box(half_extents) => EmitShape::Box {
                    half_extents: Vec3::from_array(half_extents),
                },
            };
            let blend = match config.blending {
                ParticleBlending::Alpha => ParticleBlend::Alpha,
                ParticleBlending::Additive => ParticleBlend::Additive,
            };
            let state = ParticleEmitter::new(EmitterSpec {
                position: anchor.position(projected, offset)?,
                shape,
                rate: config.rate,
                burst_count: config.burst,
                max_particles: config.capacity,
                lifetime: config.lifetime,
                velocity_min: Vec3::from_array(config.velocity_min),
                velocity_max: Vec3::from_array(config.velocity_max),
                spread_degrees: config.spread_deg,
                gravity: Vec3::from_array(config.gravity),
                damping: config.damping,
                size: config.size,
                color: config.color.map(Vec4::from_array),
                blend,
                playing: config.playing,
                seed: config.seed as i64 as u64,
            })
            .map_err(|error| error.to_string())?;
            let maps =
                project_material_maps(root, config.albedo_map.as_deref(), None, None, None, None)
                    .map_err(|error| format!("particles.texture {name:?}: {error}"))?;
            emitters.insert(name.clone(), Emitter {
                state,
                maps,
                offset,
                anchor,
                event_burst: config.event_burst.clone(),
            });
        }
        let descriptors = projected
            .effect_projection
            .as_ref()
            .ok_or("effects.scene: missing descriptor")?;
        let mut retained: [usize; 3] = [0; 3];
        let mut identities = BTreeSet::new();
        let mut files = BTreeMap::<String, Arc<ModelFile>>::new();
        let mut models = BTreeMap::new();
        for (name, config) in &description.models {
            let row = descriptors
                .model_rows
                .iter()
                .find(|row| &row.name == name)
                .ok_or_else(|| format!("deformation.model: no checked GLB binding for {name:?}"))?;
            let file = match files.entry(row.path.clone()) {
                std::collections::btree_map::Entry::Occupied(entry) => Arc::clone(entry.get()),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    let root = root.ok_or("deformation.model: missing asset project root")?;
                    let asset = SceneAsset::load_deformable(root, &row.path)?;
                    if identities.insert(asset.identity.closure_sha256.clone()) {
                        for (total, size) in retained.iter_mut().zip(asset.retained_bytes) {
                            *total += size;
                        }
                        if identities.len() + projected.scene_assets.len() > MAX_SCENE_ASSETS
                            || retained[0] > MAX_RAW_TOTAL
                            || retained[1] > MAX_SKINNED_GEOMETRY
                            || retained[2] > MAX_SKINNED_GEOMETRY
                        {
                            return Err(
                                "deformation.model: mounted asset union exceeds budget".into()
                            );
                        }
                    }
                    let model = Arc::new(asset.model.clone());
                    let maps = extract_model_maps(&model)?;
                    Arc::clone(entry.insert(Arc::new(ModelFile { asset, model, maps })))
                }
            };
            models.insert(
                name.clone(),
                Model {
                    file,
                    config: config.clone(),
                    elapsed: 0.0,
                },
            );
        }
        let scene = Self {
            quad,
            emitters,
            models,
        };
        scene.synchronize(projected)?;
        Ok(scene)
    }

    pub(super) fn emitter_texture_digests(&self) -> BTreeMap<String, String> {
        self.emitters.iter().filter_map(|(id, emitter)| {
            emitter.maps.albedo.as_ref().map(|image| (id.clone(), image.sha256.clone()))
        }).collect()
    }

    pub(super) fn synchronize(&self, projected: &mut ProjectedLightingEnv) -> Result<(), String> {
        let empty = BTreeMap::new();
        self.synchronize_with_poses(projected, &empty, &empty)
    }

    pub(super) fn synchronize_with_poses(
        &self,
        projected: &mut ProjectedLightingEnv,
        dynamic_poses: &BTreeMap<String, (Vec3, Quat, Vec3)>,
        view_space_poses: &BTreeMap<String, (Vec3, Quat, Vec3)>,
    ) -> Result<(), String> {
        let mut batches = Vec::new();
        if let Some(quad) = &self.quad {
            let key = (
                quad.source_sha256.clone(),
                format!("{}#uv", quad.meshes[0].name),
            );
            projected
                .models
                .insert(key.clone(), (quad.clone(), 0, true));
            for emitter in self.emitters.values() {
                if let Some(batch) = emitter
                    .state
                    .render_batch(key.clone(), emitter.maps.clone())
                    .map_err(|error| error.to_string())?
                {
                    batches.push(batch);
                }
            }
        }
        let description = projected
            .effect_projection
            .as_ref()
            .ok_or("effects.scene: missing projected state")?;
        let start = projected.effect_batch_start.unwrap_or(projected.frame.batches.len());
        projected.deform_visuals.clear();
        for row in &description.model_rows {
            let first = start + batches.len();
            let state = self
                .models
                .get(&row.name)
                .ok_or("deformation.model: missing actor state")?;
            let pose = state.pose()?;
            let file = &state.file;
            let deformation = file
                .asset
                .deformation
                .as_ref()
                .ok_or("deformation.model: missing admitted geometry")?;
            let is_view_space = view_space_poses.contains_key(&row.name);
            let author = if let Some(&(pos, rot, scale)) = view_space_poses.get(&row.name) {
                projected.camera_to_world() * Mat4::from_scale_rotation_translation(scale, rot, pos)
            } else if let Some(&(pos, rot, scale)) = dynamic_poses.get(&row.name) {
                Mat4::from_scale_rotation_translation(scale, rot, pos)
            } else {
                Mat4::from_scale_rotation_translation(
                    Vec3::from_array(row.scale),
                    Quat::from_euler(EulerRot::YXZ, row.yaw, row.pitch, 0.0),
                    Vec3::from_array(row.position),
                )
            };
            for node in &file.asset.nodes {
                let source = node.source_index;
                let world = pose
                    .worlds
                    .get(source)
                    .copied()
                    .ok_or("deformation.model: missing node pose")?;
                let palette = pose.joint_palette(&deformation.geometry, source)?;
                for &index in &node.primitives {
                    let mesh = &file.model.meshes[index];
                    let maps = file.maps[index].clone();
                    let vis = mesh.visual.as_ref();
                    let double_sided = vis.is_some_and(|v| v.double_sided);
                    let alpha_mode = vis.map_or(AlphaModeDef::Opaque, |v| v.alpha_mode);
                    let emissive_factor = vis.map_or([0.0; 3], |v| v.emissive_factor);
                    let normal_scale = vis.map_or(1.0, |v| v.normal_scale);
                    let alpha_mask = matches!(alpha_mode, AlphaModeDef::Mask(_));
                    let is_blend = matches!(alpha_mode, AlphaModeDef::Blend);
                    let needs_uv = !maps.is_empty();
                    let mesh_name = if needs_uv {
                        format!("{}#uv", mesh.name)
                    } else {
                        mesh.name.clone()
                    };
                    let key = (file.model.source_sha256.clone(), mesh_name);
                    projected
                        .models
                        .insert(key.clone(), (file.model.clone(), index, needs_uv));
                    let mut item = InstancedLitItem::admit(
                        author * world,
                        mesh.material.base_color,
                        mesh.material.metallic,
                        mesh.material.roughness.max(0.04),
                        emissive_factor,
                    )
                    .map_err(|error| error.to_string())?;
                    if (normal_scale - 1.0).abs() > 1e-6 {
                        item = item
                            .with_normal_scale(normal_scale)
                            .map_err(|error| error.to_string())?;
                    }
                    let blend = if is_blend {
                        BlendMode::Normal
                    } else {
                        BlendMode::Opaque
                    };
                    let mut batch = InstancedLitBatch::admit(key, vec![item])
                        .map_err(|error| error.to_string())?
                        .with_material(is_blend, blend, maps)
                        .with_double_sided(double_sided)
                        .with_alpha_mask(alpha_mask)
                        .with_view_space(is_view_space);
                    let visual = vis.ok_or("deformation.model: missing primitive address")?;
                    if let Some(geometry) = deformation.geometry.meshes[visual.mesh_index]
                        .primitives[visual.primitive_index]
                        .as_ref()
                    {
                        let weights = &pose.morph_weights[source];
                        let draw =
                            DeformDraw::admit(geometry.clone(), palette.clone(), weights.to_vec())
                                .map_err(|error| error.to_string())?;
                        batch = batch.with_deformation(draw);
                    }
                    batches.push(batch);
                }
            }
            projected.deform_visuals.insert(row.name.clone(), (first..start + batches.len(), author));
        }
        projected
            .frame
            .replace_batch_suffix(start, batches)
            .map_err(|error| error.to_string())?;
        projected.effect_batch_start = Some(start);
        projected.decal_batch_start = None;
        Ok(())
    }

    pub(super) fn set_actor_clip(
        &mut self,
        name: &str,
        clip: Option<&str>,
        blend_to: Option<&str>,
        blend_weight: f32,
        looping: bool,
        reset_time: bool,
    ) -> bool {
        let Some(model) = self.models.get_mut(name) else {
            return false;
        };
        model.config.clip = clip.map(str::to_owned);
        model.config.blend_to = blend_to.map(str::to_owned);
        model.config.blend_weight = if blend_weight.is_finite() {
            blend_weight.clamp(0.0, 1.0)
        } else {
            0.0
        };
        model.config.looping = looping;
        if reset_time {
            model.elapsed = 0.0;
        }
        true
    }

    pub(super) fn place_emitters(&mut self, projected: &ProjectedLightingEnv) -> Result<(), String> {
        for emitter in self.emitters.values_mut() {
            if !matches!(emitter.anchor, EmitterAnchor::World) {
                emitter.state.set_position(emitter.anchor.position(projected, emitter.offset)?)
                    .map_err(|error| error.to_string())?;
            }
        }
        Ok(())
    }

    fn burst_event(
        &mut self,
        event: ParticleBurstEvent,
        sources: &[&str],
        point: Option<Vec3>,
    ) -> Result<(), String> {
        for emitter in self.emitters.values_mut() {
            let Some(binding) = &emitter.event_burst else { continue };
            if binding.event != event
                || binding.source.as_deref().is_some_and(|name| !sources.contains(&name))
            {
                continue;
            }
            let result = if let Some(point) = point {
                emitter.state.burst_at(binding.count, point + emitter.offset)
            } else {
                emitter.state.burst(binding.count)
            };
            result.map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    pub(super) fn pointer_burst(&mut self, args: &[SceneEventArg<'_>]) -> Result<(), String> {
        use SceneEventArg::{Bool, Float, Int, Text};
        let [Bool(hit), Text(node), Int(_), Float(x), Float(y), Float(z), ..] = args else {
            return Err("particles.event: invalid raycast arguments".into());
        };
        self.burst_event(ParticleBurstEvent::PointerDown, &[node], None)?;
        if *hit {
            self.burst_event(ParticleBurstEvent::PointerHit, &[node], Some(Vec3::new(*x, *y, *z)))?;
        }
        Ok(())
    }

    pub(super) fn physics_burst(&mut self, event: &PhysicsEvent) -> Result<(), String> {
        match event.kind {
            PhysicsEventKind::TriggerEnter => {
                self.burst_event(ParticleBurstEvent::TriggerEnter, &[&event.first.name], None)
            }
            PhysicsEventKind::CollisionStart => self.burst_event(
                ParticleBurstEvent::CollisionStart,
                &[&event.first.name, &event.second.name],
                None,
            ),
            _ => Ok(()),
        }
    }

    pub(super) fn advance(&mut self, seconds: f32) -> Result<(), String> {
        for emitter in self.emitters.values_mut() {
            emitter
                .state
                .advance(seconds)
                .map_err(|error| error.to_string())?;
        }
        for model in self
            .models
            .values_mut()
            .filter(|model| model.config.playing)
        {
            model.elapsed += seconds * model.config.time_scale;
            if !model.elapsed.is_finite() {
                return Err("deformation.step: elapsed phase overflow".into());
            }
        }
        Ok(())
    }

    pub(super) fn command(&mut self, command: &EffectsCommand) -> Result<(), String> {
        match command {
            EffectsCommand::EmitBurst { id, count } => self
                .emitter(id)?
                .state
                .burst(*count)
                .map_err(|error| error.to_string()),
            EffectsCommand::SetEmitterPlaying { id, playing } => {
                self.emitter(id)?.state.set_playing(*playing);
                Ok(())
            }
            EffectsCommand::SetModelPose {
                id,
                clip,
                blend_to,
                blend_weight,
                morph_weights,
                seconds,
            } => {
                let model = self
                    .models
                    .get_mut(id)
                    .ok_or_else(|| format!("deformation.command: unknown model {id:?}"))?;
                if !seconds.is_finite() || *seconds < 0.0 || !(0.0..=1.0).contains(blend_weight) {
                    return Err("deformation.command: invalid phase or blend weight".into());
                }
                model.elapsed = *seconds;
                model.config.clip = clip.clone();
                model.config.blend_to = blend_to.clone();
                model.config.blend_weight = *blend_weight;
                model.config.morph_weights = morph_weights.clone();
                Ok(())
            }
        }
    }

    fn emitter(&mut self, id: &str) -> Result<&mut Emitter, String> {
        self.emitters
            .get_mut(id)
            .ok_or_else(|| format!("particles.command: unknown emitter {id:?}"))
    }

    fn witness(&self) -> Result<EffectsWitness, String> {
        let emitters = self
            .emitters
            .iter()
            .map(|(name, emitter)| {
                let samples = emitter
                    .state
                    .samples()
                    .map(|sample| ParticleWitness {
                        id: sample.id,
                        position: sample.position.to_array(),
                        size: sample.size,
                        age: sample.age,
                        color: sample.color.to_array(),
                    })
                    .collect();
                (
                    name.clone(),
                    EmitterWitness {
                        active_particles: emitter.state.active_count(),
                        seed: emitter.state.spec().seed,
                        samples,
                    },
                )
            })
            .collect();
        let models = self
            .models
            .iter()
            .map(|(name, model)| {
                let pose = model.pose()?;
                let asset = model
                    .file
                    .asset
                    .deformation
                    .as_ref()
                    .ok_or("deformation.model: no asset")?;
                let nodes = model
                    .file
                    .asset
                    .nodes
                    .iter()
                    .filter(|node| !node.primitives.is_empty())
                    .map(|node| {
                        let source = node.source_index;
                        let joints = pose
                            .joint_palette(&asset.geometry, source)?
                            .iter()
                            .map(Mat4::to_cols_array)
                            .collect();
                        Ok(NodeWitness {
                            node: source,
                            matrix: pose.worlds[source].to_cols_array(),
                            joints,
                            morph_weights: pose.morph_weights[source].clone(),
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                Ok((
                    name.clone(),
                    ModelWitness {
                        clip: model.config.clip.clone(),
                        blend_to: model.config.blend_to.clone(),
                        blend_weight: model.config.blend_weight,
                        elapsed: model.elapsed,
                        nodes,
                    },
                ))
            })
            .collect::<Result<BTreeMap<_, _>, String>>()?;
        Ok(EffectsWitness {
            profile: CAP_AGE3D_PARTICLES_SKINNING,
            emitters,
            models,
        })
    }
}

impl Model {
    fn pose(&self) -> Result<DeformPose, String> {
        let asset = self
            .file
            .asset
            .deformation
            .as_ref()
            .ok_or("deformation.model: no asset")?;
        let animation = &asset.animation;
        let clip = |name: Option<&str>| {
            name.map(|name| {
                animation
                    .clips
                    .iter()
                    .position(|clip| clip.name == name)
                    .ok_or_else(|| format!("deformation.clip: unknown clip {name:?}"))
            })
            .transpose()
        };
        let phase = |index| DeformPhase {
            clip: index,
            seconds: self.elapsed,
            looping: self.config.looping,
        };
        let from = phase(clip(self.config.clip.as_deref())?);
        let to = clip(self.config.blend_to.as_deref())?.map(|index| phase(Some(index)));
        let mut pose = animation.sample(from, to, self.config.blend_weight)?;
        if let Some(weights) = &self.config.morph_weights {
            if weights.len() > MAX_MORPH_TARGETS || !weights.iter().all(|weight| weight.is_finite())
            {
                return Err("deformation.morph_weights: expected at most 8 finite weights".into());
            }
            let mut matched = false;
            for node in &self.file.asset.nodes {
                let sampled = &mut pose.morph_weights[node.source_index];
                if node.primitives.is_empty() || sampled.is_empty() {
                    continue;
                }
                if weights.len() != sampled.len() {
                    return Err(
                        "deformation.morph_weights: expected one weight per Morph Target".into(),
                    );
                }
                sampled.copy_from_slice(weights);
                matched = true;
            }
            if !matched && !weights.is_empty() {
                return Err("deformation.morph_weights: model has no Morph Targets".into());
            }
        }
        Ok(pose)
    }
}

impl LightingEnvSession {
    pub fn mount_effects(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        project_root: PathBuf,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let session = AgeSession::open_effects_modules(modules, entry).map_err(join)?;
        let interaction =
            InteractionProfile::open(session.compiled(), modules, session.scene_capabilities())?;
        let mut current = project_interaction(
            &interaction,
            session.compiled(),
            None,
            Some(&project_root),
            pixels,
            default_eye,
            default_vp,
            None,
        )?;
        let effects = EffectsScene::from_projected(&mut current, Some(&project_root))?;
        let mut mounted = PreparedLightingEnv {
            session,
            #[cfg(windows)]
            ac: None,
            #[cfg(windows)]
            a2r: None,
            project_root: Some(project_root),
            current,
            interaction: Some(interaction),
            wave2_life_ticks: false,
            wave2_effects: None,
        }
        .mount(runtime, pixels, default_eye, default_vp)?;
        mounted.effects = Some(effects);
        Ok(mounted)
    }

    pub fn effects_witness(&self) -> Result<EffectsWitness, String> {
        self.effects
            .as_ref()
            .ok_or("effects.scene: no active effects")?
            .witness()
    }

    pub fn effects_controls(&self) -> Option<&'static str> {
        self.effects.as_ref().map(|effects| {
            if effects.emitters.is_empty() {
                "R to restart"
            } else {
                "Space for a particle burst  |  R to restart"
            }
        })
    }

    pub fn burst_first_emitter(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
        let emitter = self
            .effects
            .as_ref()
            .and_then(|effects| effects.emitters.first_key_value());
        if let Some((id, emitter)) = emitter {
            let command = EffectsCommand::EmitBurst {
                id: id.clone(),
                count: emitter.state.spec().burst_count.max(1),
            };
            self.effects_command(runtime, &command)?;
        }
        Ok(())
    }

    pub fn effects_command(
        &mut self,
        runtime: &mut SurfaceRuntime,
        command: &EffectsCommand,
    ) -> Result<(), String> {
        self.step_effects(
            runtime,
            0.0,
            CameraControlInput::default(),
            Some(command),
            None,
        )
    }

    pub(super) fn reset_effects(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        let compiled = self.session.compiled();
        let profile = InteractionProfile::open(
            compiled,
            self.session.scene_modules(),
            self.session.scene_capabilities(),
        )?;
        let mut candidate = project_interaction(
            &profile,
            compiled,
            None,
            self.project_root.as_deref(),
            self.pixels,
            self.default_eye,
            self.default_vp,
            Some(&self.current),
        )?;
        let effects = EffectsScene::from_projected(&mut candidate, self.project_root.as_deref())?;
        let uploads = publish(
            runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, 0.0,
        )?;
        self.current = candidate;
        self.interaction = Some(profile);
        self.effects = Some(effects);
        self.generation = next;
        self.mesh_uploads += uploads;
        self.elapsed = 0.0;
        Ok(())
    }

    pub(super) fn step_effects(
        &mut self,
        runtime: &mut SurfaceRuntime,
        seconds: f32,
        input: CameraControlInput,
        command: Option<&EffectsCommand>,
        dispatch: Option<Box<Dispatch<'_>>>,
    ) -> Result<(), String> {
        if self.wave2.is_some() {
            return self.step_wave2(
                runtime,
                super::wave2::Wave2Input {
                    seconds,
                    camera: input,
                    effects: command,
                    ..Default::default()
                },
            );
        }
        let next = self.next_generation(runtime)?;
        let elapsed = self.elapsed + seconds;
        if !seconds.is_finite() || seconds < 0.0 || !elapsed.is_finite() {
            return Err("effects.step: elapsed must be finite and nonnegative".into());
        }
        let profile = self
            .interaction
            .as_ref()
            .ok_or("effects.scene: missing profile")?;
        let mut effects = self
            .effects
            .clone()
            .ok_or("effects.scene: no active effects")?;
        if let Some(command) = command {
            effects.command(command)?;
        }
        effects.advance(seconds)?;
        let limits = ExecLimits::default();
        let operation = || {
            let has_dispatch = dispatch.is_some();
            if let Some(events) = &profile.events {
                if let Some(dispatch) = dispatch {
                    dispatch(events, &limits)?;
                }
                if let Some(command) = command {
                    events.effects_event(command, &limits)?;
                }
            }
            let mut candidate = if has_dispatch
                || (command.is_some() && profile.events.is_some())
                || self.current.time_varying
            {
                project_interaction(
                    profile,
                    self.session.compiled(),
                    (elapsed > 0.0).then_some(elapsed),
                    self.project_root.as_deref(),
                    self.pixels,
                    self.default_eye,
                    self.default_vp,
                    Some(&self.current),
                )?
            } else {
                self.current.clone()
            };
            effects.synchronize(&mut candidate)?;
            candidate.advance_camera(&self.current, input, seconds)?;
            let uploads = publish(
                runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, elapsed,
            )?;
            Ok((candidate, uploads))
        };
        let (candidate, uploads) = match &profile.events {
            Some(events) => events.transaction(&limits, operation),
            None => operation(),
        }?;
        self.current = candidate;
        self.effects = Some(effects);
        self.elapsed = elapsed;
        self.generation = next;
        self.mesh_uploads += uploads;
        Ok(())
    }
}
