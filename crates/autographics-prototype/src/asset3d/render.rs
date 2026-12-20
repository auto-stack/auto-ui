//! GPU preparation and retained AGE batches. Can use the caller's MeshStore.
use super::human::{action::Track, cloth::Simulation, dynamics::Motion};
use super::human::{
    complexion::SurfaceSpec,
    expression::{self, ExpressionPose, FacialPose},
};
use super::{
    recipe::{Environment, Map},
    Attachment, CompiledScene, Shot,
};
use crate::{
    render3d::{
        lighting_env::{DirectionalShadowDef, LightingEnvError},
        *,
    },
    renderer::device::GpuDevice,
};
use glam::{Mat4, Vec3};
use std::sync::Arc;

impl Environment {
    pub(super) fn frame(&self, shot: &Shot, size: [u32; 2]) -> Result<LightingEnvFrame, String> {
        let camera = shot.camera(size)?;
        let setup = || -> Result<LightingEnvFrame, LightingEnvError> {
            let sun = DirLightDef::admit(self.sun, self.sun_color, self.sun_energy)?;
            let sky = SkyDef::admit(self.sun, 6., 0.95, 0.0009, 0.68, 0.81)?;
            let light = HemisphereLightDef::admit([0.51, 0.65, 0.82], [0.24, 0.19, 0.16], 0.36)?;
            let environment = EnvLightDef::admit(
                "sky",
                0.56,
                [0.36, 0.51, 0.68],
                [0.73, 0.79, 0.83],
                [0.12, 0.10, 0.09],
            )?;
            let mut points = Vec::new();
            for p in &self.lights {
                points.push(PointLightDef::admit(
                    p.position, p.color, p.energy, p.distance, 2.,
                )?);
            }
            let fog = FogDef::admit("exp2", self.fog, 0., 100., self.density, 0., 0.)?;
            let shadow = DirectionalShadowDef::admit(
                self.shadow_center.into(),
                self.shadow_radius,
                0.0006,
                0.94,
            )?;
            let fx = PostFxDef::admit("aces", self.exposure, true, 1.05, 0.26, 0.58)?
                .with_ssao_dof(true, 0.51, 1.32, false, 4., 2., 1.)?
                .with_cinematic(PostFxCinematicDef {
                    agx_mix: 0.20,
                    contrast: 0.12,
                    vignette: 0.14,
                    fxaa_enabled: true,
                    sharpen: 0.25,
                    ..Default::default()
                })?;
            let mut frame = LightingEnvFrame::admit(
                camera.eye,
                Some(camera.view_proj()),
                Some(light),
                vec![sun],
                points,
                vec![],
                Some(sky),
                Some(environment),
                Some(fog),
                vec![],
            )?
            .with_directional_shadow(Some(shadow))
            .with_shadow_size(self.shadow_size)?
            .with_pmrem_ibl(true)
            .with_postfx(Some(fx))
            .with_wet_plane(self.wet_y, self.wet_strength, shot.time)?;
            frame.set_clouds(self.clouds, shot.time)?;
            Ok(frame)
        };
        if !self
            .sun_color
            .iter()
            .chain(&self.fog)
            .chain(self.lights.iter().flat_map(|p| p.color.iter()))
            .all(|c| (0.0..=8.0).contains(c))
        {
            return Err("environment colors must be 0..8".into());
        }
        setup().map_err(|e| format!("environment: {e}"))
    }
}

#[derive(Default)]
pub(super) struct BakeCache {
    skins: Vec<(SurfaceSpec, MaterialMaps)>,
    baker: Option<ProceduralPbrBaker>,
    sets: Vec<(ProceduralPbrSpec, MaterialMaps)>,
}
impl BakeCache {
    fn skin(&mut self, spec: SurfaceSpec) -> Result<MaterialMaps, String> {
        if let Some((_, maps)) = self.skins.iter().find(|(s, _)| *s == spec) {
            return Ok(maps.clone());
        }
        let maps = spec.bake()?;
        self.skins.push((spec, maps.clone()));
        Ok(maps)
    }
    pub(super) fn get(
        &mut self,
        gpu: &GpuDevice,
        spec: &ProceduralPbrSpec,
    ) -> Result<MaterialMaps, String> {
        if let Some((_, maps)) = self.sets.iter().find(|(key, _)| key == spec) {
            return Ok(maps.clone());
        }
        if self.baker.is_none() {
            self.baker = Some(ProceduralPbrBaker::new(gpu.device()).map_err(|e| e.to_string())?);
        }
        let maps = self
            .baker
            .as_ref()
            .unwrap()
            .bake(gpu, spec)
            .map_err(|e| e.to_string())?;
        self.sets.push((spec.clone(), maps.clone()));
        Ok(maps)
    }
}

impl CompiledScene {
    pub fn bake_skin(&self, mesh: &str, size: u32) -> Result<MaterialMaps, String> {
        let mut detail = self
            .0
            .recipe
            .meshes
            .get(mesh)
            .and_then(|m| m.human_profile())
            .map(|p| p.resolve_identity())
            .transpose()?
            .and_then(|p| p.surface())
            .ok_or("expected a human mesh with skin_detail, complexion or groom")?;
        detail.skin.size = size;
        detail.bake()
    }
    /// Export-quality bake. An explicit size overrides the preview resolution
    /// without changing the recipe, runtime maps or scene budget.
    pub fn bake_material(
        &self,
        gpu: &GpuDevice,
        name: &str,
        size: u32,
    ) -> Result<MaterialMaps, String> {
        let recipe = &self.0.recipe;
        let material = recipe
            .materials
            .get(name)
            .ok_or_else(|| format!("unknown material '{name}'"))?;
        let mut spec = material
            .bake(recipe.seed)?
            .ok_or("material needs a procedural preset")?;
        spec.size = size;
        ProceduralPbrBaker::new(gpu.device())
            .map_err(|e| e.to_string())?
            .bake(gpu, &spec)
            .map_err(|e| e.to_string())
    }

    /// Upload into a game-owned mesh store. All identical bake specifications
    /// in this recipe share the same three Arc-backed maps across every batch.
    pub fn instantiate(
        &self,
        gpu: &GpuDevice,
        store: &mut MeshStore,
    ) -> Result<SceneInstance, String> {
        self.instantiate_cached(gpu, store, &mut BakeCache::default())
    }
    pub(super) fn instantiate_cached(
        &self,
        gpu: &GpuDevice,
        store: &mut MeshStore,
        cache: &mut BakeCache,
    ) -> Result<SceneInstance, String> {
        let data = &self.0;
        let mut keys = Map::new();
        for (id, model) in &data.models {
            let name = store
                .get_or_upload_scene_with_uv(gpu, model, 0)
                .map_err(|e| e.to_string())?
                .0;
            keys.insert(id.clone(), (id.clone(), name));
        }
        let mut maps = Vec::new();
        for spec in &data.bakes {
            maps.push(cache.get(gpu, spec)?);
        }
        let mut frame = data
            .recipe
            .environment
            .frame(&self.shots()[0], self.size())?;
        let mut batches = Vec::new();
        let mut dynamic = Vec::new();
        let mut skinned = Vec::new();
        for ((mesh, mat, skin), rows) in &data.layout.groups {
            let (template, index) = data.materials[mat];
            let detail = data.humans.get(mesh).and_then(|p| p.surface());
            let material = match detail {
                Some(spec) => cache.skin(spec)?,
                None => index.map(|i| maps[i].clone()).unwrap_or_default(),
            };
            for chunk in rows.chunks(MAX_INSTANCED_BATCH) {
                if let Some(index) = *skin {
                    let mut variants = vec![keys[mesh].clone()];
                    for level in data.levels[index].iter() {
                        let model = &level.model;
                        let name = store
                            .get_or_upload_scene_with_uv(gpu, model, 0)
                            .map_err(|e| e.to_string())?
                            .0;
                        variants.push((model.source_sha256.clone(), name));
                    }
                    skinned.push(SkinSlot {
                        cloth: Simulation::default(),
                        hair: Motion::default(),
                        batch: batches.len(),
                        index,
                        variants,
                        selected: None,
                    });
                }
                let mut items = Vec::with_capacity(chunk.len());
                for &a in chunk {
                    if a.bone.is_some() {
                        dynamic.push((batches.len(), items.len(), a));
                    }
                    items.push(InstancedLitItem {
                        model: a.local,
                        ..template
                    });
                }
                let mut batch = InstancedLitBatch::admit(keys[mesh].clone(), items)
                    .map_err(|e| e.to_string())?
                    .with_material(false, BlendMode::Opaque, material.clone());
                if let Some(surface) = detail {
                    batch = batch
                        .with_skin_scatter(true)
                        .with_character_surface(surface.look.is_some(), surface.hair.is_some());
                    if surface.hair.is_some() {
                        batch = batch.with_double_sided(true).with_alpha_mask(true);
                    }
                }
                if data.recipe.materials[mat].wet {
                    batch = batch.with_wet_surface();
                }
                batches.push(batch);
            }
        }
        frame
            .replace_batch_suffix(0, batches)
            .map_err(|e| e.to_string())?;
        let mut instance = SceneInstance {
            scene: self.clone(),
            frame,
            dynamic,
            skinned,
            expression: None,
            facial: None,
            speech: None,
            overrides: Map::new(),
        };
        instance.animate(self.shots()[0].time)?;
        Ok(instance)
    }

    pub fn renderer(
        &self,
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
    ) -> Result<SceneRenderer, String> {
        let mut store = MeshStore::default();
        let instance = self.instantiate(gpu, &mut store)?;
        let pipeline = MeshPipeline::new_scene(gpu, format).map_err(|e| e.to_string())?;
        Ok(SceneRenderer {
            instance,
            pipeline,
            store,
        })
    }
}

struct SkinSlot {
    cloth: Simulation,
    hair: Motion,
    batch: usize,
    index: usize,
    variants: Vec<(String, String)>,
    selected: Option<usize>,
}
pub struct SceneInstance {
    speech: Option<Arc<Track>>,
    scene: CompiledScene,
    pub(super) frame: LightingEnvFrame,
    dynamic: Vec<(usize, usize, Attachment)>,
    skinned: Vec<SkinSlot>,
    expression: Option<ExpressionPose>,
    facial: Option<FacialPose>,
    overrides: Map<String>,
}
impl SceneInstance {
    pub fn set_speech_track(&mut self, track: Option<Arc<Track>>) -> Result<(), String> {
        if let Some(t) = &track {
            t.validate()?;
            if !self.skinned.iter().any(|s| {
                self.scene
                    .0
                    .humans
                    .get(&s.variants[0].0)
                    .is_some_and(|p| p.action.is_some())
            }) {
                return Err("speech track requires an action-enabled human".into());
            }
        }
        self.speech = track;
        Ok(())
    }
    /// Include inactive detail levels when pruning a game-owned mesh store.
    pub fn resident_model_ids(&self) -> impl Iterator<Item = &str> {
        self.frame.batches.iter().map(|b| b.mesh.0.as_str()).chain(
            self.skinned
                .iter()
                .flat_map(|s| s.variants.iter().map(|v| v.0.as_str())),
        )
    }
    pub fn set_expression(&mut self, pose: Option<ExpressionPose>) -> Result<(), String> {
        if let Some(p) = pose {
            p.validate()?;
            if !self.skinned.iter().any(|s| {
                self.scene.0.humans.get(&s.variants[0].0).is_some_and(|p| {
                    p.native_face || p.portrait.is_some() || p.expressions.is_some()
                })
            }) {
                return Err("no procedural expression channels in this instance".into());
            }
        }
        self.expression = pose;
        Ok(())
    }
    pub fn set_facial_pose(&mut self, pose: Option<FacialPose>) -> Result<(), String> {
        if let Some(p) = pose {
            p.validate()?;
            if !self.skinned.iter().any(|s| {
                self.scene
                    .0
                    .humans
                    .get(&s.variants[0].0)
                    .is_some_and(|p| p.native_face || p.portrait.is_some())
            }) {
                return Err("facial pose requires portrait or native_face".into());
            }
        }
        self.facial = pose;
        Ok(())
    }
    pub(super) fn reset_detail(&mut self) {
        self.speech = None;
        self.facial = None;
        self.expression = None;
        for slot in &mut self.skinned {
            slot.selected = None;
            slot.cloth = Simulation::default();
            slot.hair = Motion::default();
        }
    }
    pub fn lod_selections(&self) -> Vec<super::lod::Selection> {
        self.skinned
            .iter()
            .filter(|s| s.variants.len() > 1)
            .map(|s| {
                let level = s.selected.unwrap_or(0);
                let full = &self.scene.0.models[&s.variants[0].0].meshes[0];
                let chosen = if level == 0 {
                    full
                } else {
                    &self.scene.0.levels[s.index][level - 1].model.meshes[0]
                };
                super::lod::Selection {
                    batch: s.batch,
                    level,
                    vertices: chosen.positions.len(),
                    triangles: chosen.indices.len() / 3,
                    full_triangles: full.indices.len() / 3,
                }
            })
            .collect()
    }
    pub fn frame(&self) -> &LightingEnvFrame {
        &self.frame
    }

    /// Override one rig type for all of its instances. None restores authored clips.
    pub fn set_clip(&mut self, rig: &str, clip: Option<&str>) -> Result<(), String> {
        if !self.scene.0.layout.skeletons.iter().any(|s| s.rig == rig) {
            return Err(format!("no instances of rig '{rig}'"));
        }
        if let Some(name) = clip {
            self.scene.0.recipe.rigs[rig].check_clip(name)?;
            self.overrides.insert(rig.into(), name.into());
        } else {
            self.overrides.remove(rig);
        }
        Ok(())
    }
    /// Update attachments and skin palettes. Games may supply their own camera and lights.
    pub fn animate(&mut self, seconds: f32) -> Result<(), String> {
        let poses = self.scene.0.poses(seconds, &self.overrides)?;
        self.apply_pose(&poses, seconds, Mat4::IDENTITY, self.frame.eye_pos)
    }
    pub(super) fn apply_pose(
        &mut self,
        poses: &[Vec<Mat4>],
        time: f32,
        root: Mat4,
        eye: Vec3,
    ) -> Result<(), String> {
        for &(batch, row, a) in &self.dynamic {
            let world = a.resolve(poses);
            if !world.is_finite() {
                return Err("non-finite animated transform".into());
            }
            self.frame.batches[batch].items[row].model = world;
        }
        for slot in &mut self.skinned {
            let (batch, index) = (slot.batch, slot.index);
            let part = &self.scene.0.layout.skins[index];
            let binding = &self.scene.0.bindings[index];
            let target = &mut self.frame.batches[batch];
            // AGE multiplies by model after skinning. Convert world-space joint
            // poses into this individual mesh's local space exactly once.
            let to_mesh = target.items[0].model.inverse();
            let mut palette = binding.palette(&poses[part.skeleton])?;
            for m in &mut palette {
                *m = to_mesh * *m * part.mesh_to_rig;
            }
            let profile = self.scene.0.humans.get(&slot.variants[0].0);
            let mut geometry = binding.geometry.clone();
            if let Some(lod) = profile.and_then(|p| p.lod) {
                let model = root * target.items[0].model;
                let distance = eye.distance(model.transform_point3(Vec3::Y * 0.9));
                let level = lod.select(distance, slot.selected);
                if slot.selected != Some(level) {
                    target.mesh.clone_from(&slot.variants[level]);
                    slot.selected = Some(level);
                }
                if level > 0 {
                    geometry = self.scene.0.levels[index][level - 1].geometry.clone();
                }
            }
            let weights = if let Some(p) = profile {
                let name = &self.scene.0.layout.skeletons[part.skeleton].rig;
                expression::weights(
                    *p,
                    &self.scene.0.recipe.rigs[name],
                    &poses[part.skeleton],
                    time,
                    self.expression,
                    self.facial,
                    self.speech.as_ref().map(|t| t.sample(time)),
                )?
            } else {
                vec![]
            };
            let mut patches = [None, None];
            if let Some(fx) = self.scene.0.secondary.get(&slot.variants[0].0) {
                let name = &self.scene.0.layout.skeletons[part.skeleton].rig;
                let rig = &self.scene.0.recipe.rigs[name];
                let mesh_world = root * target.items[0].model;
                if let Some(panel) = &fx.cloth {
                    patches[0] = Some(slot.cloth.step(panel, rig, &palette, mesh_world, time)?);
                }
                if let Some(hair) = &fx.hair {
                    patches[1] = Some(slot.hair.step(hair, rig, &palette, mesh_world, time)?);
                }
            }
            let mut draw = skinning::DeformDraw::admit(geometry, palette, weights)
                .map_err(|e| e.to_string())?;
            for (i, patch) in patches.into_iter().enumerate() {
                let Some((start, positions, normals)) = patch else {
                    continue;
                };
                if positions.len() != normals.len() {
                    return Err("mismatched simulated attributes".into());
                }
                let end = start + positions.len();
                let level = slot.selected.unwrap_or(0);
                let (offset, rows) = if level > 0 {
                    let map = &self.scene.0.levels[index][level - 1].source;
                    let a = map.partition_point(|&id| (id as usize) < start);
                    let b = map.partition_point(|&id| (id as usize) < end);
                    (
                        a,
                        map[a..b]
                            .iter()
                            .map(|&id| {
                                let j = id as usize - start;
                                [positions[j], normals[j]]
                            })
                            .collect(),
                    )
                } else {
                    (
                        start,
                        positions
                            .into_iter()
                            .zip(normals)
                            .map(|(p, n)| [p, n])
                            .collect(),
                    )
                };
                draw.set_patch(i, offset, rows)?;
            }
            target.set_deformation(draw);
        }
        Ok(())
    }
    pub fn update(
        &mut self,
        shot: &Shot,
        size: [u32; 2],
        weather_time: f32,
    ) -> Result<Mat4, String> {
        let vp = shot.camera(size)?.view_proj();
        if !weather_time.is_finite() {
            return Err("non-finite weather time".into());
        }
        self.frame.eye_pos = Vec3::from_array(shot.eye);
        self.animate(shot.time)?;
        let e = &self.scene.0.recipe.environment;
        self.frame
            .set_clouds(e.clouds, weather_time)
            .map_err(|e| e.to_string())?;
        self.frame
            .set_wet_plane(e.wet_y, e.wet_strength, weather_time)
            .map_err(|e| e.to_string())?;
        self.frame.camera_vp = Some(vp);
        Ok(vp)
    }
}

pub trait FrameSource {
    fn frame(&self) -> &LightingEnvFrame;
    fn update(&mut self, shot: &Shot, size: [u32; 2], weather: f32) -> Result<Mat4, String>;
}
impl FrameSource for SceneInstance {
    fn frame(&self) -> &LightingEnvFrame {
        self.frame()
    }
    fn update(&mut self, shot: &Shot, size: [u32; 2], weather: f32) -> Result<Mat4, String> {
        self.update(shot, size, weather)
    }
}
pub struct SceneRenderer<I = SceneInstance> {
    pub instance: I,
    pub(super) store: MeshStore,
    pub(super) pipeline: MeshPipeline,
}
impl<I: FrameSource> SceneRenderer<I> {
    /// A second depth-tested pass measures actual geometry coverage. Sky and
    /// post-processing are disabled so a cloud-only frame cannot pass the gate.
    pub fn render_mask(
        &mut self,
        gpu: &GpuDevice,
        view: &wgpu::TextureView,
        size: [u32; 2],
        shot: &Shot,
    ) -> Result<(), String> {
        let vp = self.instance.update(shot, size, 0.)?;
        self.mask_pass(gpu, view, size, shot, vp, None)
    }
    pub(super) fn mask_pass(
        &mut self,
        gpu: &GpuDevice,
        view: &wgpu::TextureView,
        size: [u32; 2],
        shot: &Shot,
        vp: Mat4,
        select: Option<std::ops::Range<usize>>,
    ) -> Result<(), String> {
        let mut batches = self.instance.frame().batches.clone();
        for (index, batch) in batches.iter_mut().enumerate() {
            let albedo = if batch.alpha_mask {
                batch.maps.albedo.take()
            } else {
                None
            };
            batch.maps = MaterialMaps {
                albedo,
                ..Default::default()
            };
            batch.transparent = false;
            batch.blending = BlendMode::Opaque;
            for item in &mut batch.items {
                item.color = [0., 0., 0., item.color[3]];
                item.emissive = if select.as_ref().is_none_or(|r| r.contains(&index)) {
                    [1.; 3]
                } else {
                    [0.; 3]
                };
            }
        }
        let mask = LightingEnvFrame::admit(
            shot.eye.into(),
            Some(vp),
            None,
            vec![],
            vec![],
            vec![],
            None,
            None,
            None,
            batches,
        )
        .map_err(|e| e.to_string())?;
        self.pipeline
            .render_lighting_env(
                gpu,
                view,
                size[0],
                size[1],
                [0., 0., 0., 1.],
                &vp,
                &self.store,
                &mask,
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn render(
        &mut self,
        gpu: &GpuDevice,
        view: &wgpu::TextureView,
        size: [u32; 2],
        shot: &Shot,
    ) -> Result<Render3dStats, String> {
        self.render_at(gpu, view, size, shot, shot.time)
    }
    /// Separate the weather clock so that animated sky and water cannot pass
    /// the motion gate on behalf of a static model.
    pub fn render_at(
        &mut self,
        gpu: &GpuDevice,
        view: &wgpu::TextureView,
        size: [u32; 2],
        shot: &Shot,
        weather_time: f32,
    ) -> Result<Render3dStats, String> {
        let vp = self.instance.update(shot, size, weather_time)?;
        self.pipeline
            .render_lighting_env(
                gpu,
                view,
                size[0],
                size[1],
                [0.1, 0.12, 0.15, 1.],
                &vp,
                &self.store,
                self.instance.frame(),
            )
            .map_err(|e| format!("shot '{}': {e}", shot.name))
    }
}
