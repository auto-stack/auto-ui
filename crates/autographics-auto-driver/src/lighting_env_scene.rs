//! Mount checked `age3d.lighting-env.v1` + `age3d.procedural-instancing.v1`
//! scenes through the shared 3D surface runtime and GPU LightingEnv pipeline.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
#[cfg(windows)]
use std::rc::Rc;
use std::sync::Arc;

#[cfg(windows)]
use ace_av::age_package::project_lighting_env;
use ace_av::age_package::{
    observe_interaction_models, observe_lighting_env, project_effects3d, project_interaction_models, ExecLimits,
    InteractionEventSession,
    ObservedInteractionModel3d, ObservedLightingEnvScene,
};
use ace_core::source::age_component::ScenarioOp;
use ace_core::source::age_package::AgePackageCompilation;
use agp::assets::textured::AlphaModeDef;
use agp::assets::ModelData;
use agp::core::composition::{SurfaceId, ViewId};
use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::camera_controls::{
    CameraControlInput, CameraController3d, CameraMode,
};
use agp::render3d::lighting_env::{
    BlendMode, DirLightDef, DirectionalShadowDef, EnvLightDef, FogDef, HemisphereLightDef,
    InstancedLitBatch, InstancedLitItem, LightingEnvFrame, MaterialImage, MaterialMaps,
    PointLightDef, SkyDef, SpotLightDef, MAX_POINT_LIGHTS,
};
use agp::render3d::postfx::PostFxDef;
use agp::render3d::pipeline::{MeshPipeline, MeshStore, Render3dStats};
use agp::render3d::procedural::{generate_primitive, PrimitiveKind, PrimitiveSpec};
use agp::render3d::{Camera3d, Projection};
use agp::renderer::target::OffscreenTarget;
use glam::{EulerRot, Mat4, Quat, Vec3};

#[cfg(windows)]
use crate::a2r_asset::{A2rAssetGuest, A2rAssetModule};
#[cfg(windows)]
use crate::ac_asset::{AcAssetGuest, AcAssetModule, AssetProfile, CandidateState};
use crate::age_session::AgeSession;
use crate::authoring::assets::{MAX_SCENE_ASSETS, MAX_SCENE_GEOMETRY, MAX_SCENE_RAW};
use crate::authoring::scene_assets::SceneAsset;
use crate::procedural_scene::{spec_from_observed, DEFAULT_SKY};

mod interaction;
mod advanced_sim;
mod compute_shader;
mod gaussian_splat;
mod large_scene;
mod physics;
mod effects;
mod entities;
mod racing;
mod wave2;
mod wave3;

#[cfg(windows)]
pub use wave3::Wave3Module;
pub use wave3::{PreparedWave3, Wave3SceneProfile, Wave3Witness};
use wave3::{Wave3Command, Wave3State};

pub use advanced_sim::{
    AdvancedSimWitness, IkWitness, KeyframeWitness, NavAgentWitness, PostFxAdvWitness,
    TransmissionWitness,
};
use advanced_sim::AdvancedSimState;

pub use gaussian_splat::{GaussianSplatWitness, SplatWitness};
use gaussian_splat::GaussianSplatState;

pub use compute_shader::{
    ComputeParticlesWitnessEntry, ComputeShaderWitness, CustomMaterialWitnessEntry,
};
use compute_shader::ComputeShaderState;

use effects::{EffectsProjection, EffectsScene};
pub use effects::EffectsWitness;
use large_scene::LargeSceneState;
pub use large_scene::LargeSceneWitness;
use interaction::camera_config;
use interaction::InteractionProfile;
pub use interaction::{PickingEvent3d, PointerPhase3d};
pub use physics::{EventWitness, PhysicsInput, PhysicsWitness, VehicleTelemetry};
use physics::{PhysicsScene, VisualRow};
#[cfg(windows)]
pub use wave2::{Wave2Module, Wave2SceneProfile};

#[derive(Clone)]
struct ProjectedLightingEnv {
    models: BTreeMap<(String, String), (Arc<ModelData>, usize, bool)>,
    frame: LightingEnvFrame,
    view_proj: Mat4,
    camera: Camera3d,
    controller: Option<CameraController3d>,
    camera_target: Vec3,
    time_varying: bool,
    picks: Vec<PickBatch>,
    scene_assets: BTreeMap<String, (Arc<SceneAsset>, Arc<ModelData>, Arc<Vec<MaterialMaps>>)>,
    primitive_cache: BTreeMap<String, Arc<ModelData>>,
    texture_cache: BTreeMap<(Option<PathBuf>, String, bool), MaterialImage>,
    physics_visuals: BTreeMap<String, VisualRow>,
    physics_camera_target: Option<(String, Vec3, bool)>,
    physics_camera_attached: bool,
    physics_camera_heading: Option<(f32, f32)>,
    view_space: Vec<(usize, Mat4, String)>,
    deform_visuals: BTreeMap<String, (std::ops::Range<usize>, Mat4)>,
    triplanar_eligible: Vec<usize>,
    effect_projection: Option<EffectsProjection>,
    effect_batch_start: Option<usize>,
    decal_batch_start: Option<usize>,
    large_scene_batch_start: Option<usize>,
    advanced_sim_batch_start: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceDecalKind {
    BulletHole,
    BlastScorch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceDecal {
    pub kind: SurfaceDecalKind,
    pub position: Vec3,
    pub normal: Vec3,
    pub size: f32,
    pub rotation: f32,
    pub alpha: f32,
}

pub const MAX_SURFACE_DECALS: usize = 64;

#[derive(Clone)]
struct PickBatch {
    batch: usize,
    name: String,
    instanced: bool,
}

/// CPU-validated lighting-env scene candidate awaiting atomic publication onto a
/// live `LightingEnvSession`. Dropping it leaves GPU state untouched.
pub struct LightingEnvCandidate {
    owner: u64,
    generation: u64,
    modules: Vec<(String, String)>,
    entry: String,
    compiled: AgePackageCompilation,
    projected: ProjectedLightingEnv,
    interaction: Option<InteractionProfile>,
    physics: Option<PhysicsScene>,
    effects: Option<EffectsScene>,
}

pub struct PreparedLightingEnv {
    session: AgeSession,
    #[cfg(windows)]
    ac: Option<AcAssetGuest>,
    #[cfg(windows)]
    a2r: Option<A2rAssetGuest>,
    project_root: Option<PathBuf>,
    current: ProjectedLightingEnv,
    interaction: Option<InteractionProfile>,
    wave2_life_ticks: bool,
    wave2_effects: Option<EffectsScene>,
}

pub struct LightingEnvSession {
    session: AgeSession,
    #[cfg(windows)]
    ac: Option<AcAssetGuest>,
    #[cfg(windows)]
    a2r: Option<A2rAssetGuest>,
    #[cfg(windows)]
    a2r_messages: Vec<String>,
    surface: SurfaceId,
    view: ViewId,
    generation: u64,
    device: u64,
    elapsed: f32,
    mesh_uploads: u64,
    pixels: [f32; 2],
    default_eye: Vec3,
    default_vp: Mat4,
    project_root: Option<PathBuf>,
    current: ProjectedLightingEnv,
    interaction: Option<InteractionProfile>,
    physics: Option<PhysicsScene>,
    effects: Option<EffectsScene>,
    large_scene: Option<LargeSceneState>,
    compute_shader: Option<ComputeShaderState>,
    advanced_sim: Option<AdvancedSimState>,
    gaussian_splat: Option<GaussianSplatState>,
    wave2: Option<wave2::SessionState>,
    wave3: Option<Wave3State>,
    poses: entities::PoseState,
    entity_layer: Option<entities::EntityLayer>,
    follow_target_override: Option<Vec3>,
    night_factor: f32,
    camera_fov_override: Option<f32>,
    camera_view_fov_override: Option<f32>,
    primitive_triplanar_scale: f32,
    camera_eye_y_offset: f32,
    camera_ots_offset: Vec3,
    camera_distance_override: Option<f32>,
    camera_terrain_clearance: f32,
    camera_lateral_offset: f32,
    camera_roll_rad: f32,
    camera_third_person_dist: Option<f32>,
    camera_third_person_offset: Vec3,
    camera_pose_override: Option<(Vec3, Vec3)>,
    directional_shadow: Option<DirectionalShadowDef>,
    stylized_cel_rim: f32,
    pmrem_ibl: bool,
    world_weathering: f32,
    postfx_override: Option<PostFxDef>,
    dynamic_point_lights: Vec<PointLightDef>,
    surface_decals: Vec<SurfaceDecal>,
    vehicle_handling: Option<agp::physics3d::VehicleHandling>,
}

impl PreparedLightingEnv {
    #[cfg(windows)]
    pub fn prepare_ac(
        modules: &[(String, String)],
        entry: &str,
        module_output: &Path,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        Self::prepare_ac_inner(
            modules,
            entry,
            None,
            AssetProfile::LightingEnv,
            module_output,
            pixels,
            default_eye,
            default_vp,
        )
    }

    #[cfg(windows)]
    pub fn load_ac(
        modules: &[(String, String)],
        entry: &str,
        module_directory: &Path,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        Self::load_ac_inner(
            modules,
            entry,
            None,
            AssetProfile::LightingEnv,
            module_directory,
            pixels,
            default_eye,
            default_vp,
        )
    }

    #[cfg(windows)]
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_ac_materials_postfx(
        modules: &[(String, String)],
        entry: &str,
        project_root: Option<PathBuf>,
        module_output: &Path,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        Self::prepare_ac_inner(
            modules,
            entry,
            project_root,
            AssetProfile::PostFx,
            module_output,
            pixels,
            default_eye,
            default_vp,
        )
    }

    #[cfg(windows)]
    #[allow(clippy::too_many_arguments)]
    pub fn load_ac_materials_postfx(
        modules: &[(String, String)],
        entry: &str,
        project_root: Option<PathBuf>,
        module_directory: &Path,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        Self::load_ac_inner(
            modules,
            entry,
            project_root,
            AssetProfile::PostFx,
            module_directory,
            pixels,
            default_eye,
            default_vp,
        )
    }

    #[cfg(windows)]
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_a2r(
        modules: &[(String, String)],
        entry: &str,
        module_output: &Path,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        Self::prepare_a2r_inner(
            modules,
            entry,
            None,
            AssetProfile::LightingEnv,
            module_output,
            pixels,
            default_eye,
            default_vp,
        )
    }

    #[cfg(windows)]
    pub fn load_a2r(
        modules: &[(String, String)],
        entry: &str,
        module_directory: &Path,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        Self::load_a2r_inner(
            modules,
            entry,
            None,
            AssetProfile::LightingEnv,
            module_directory,
            pixels,
            default_eye,
            default_vp,
        )
    }

    #[cfg(windows)]
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_a2r_materials_postfx(
        modules: &[(String, String)],
        entry: &str,
        project_root: Option<PathBuf>,
        module_output: &Path,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        Self::prepare_a2r_inner(
            modules,
            entry,
            project_root,
            AssetProfile::PostFx,
            module_output,
            pixels,
            default_eye,
            default_vp,
        )
    }

    #[cfg(windows)]
    #[allow(clippy::too_many_arguments)]
    pub fn load_a2r_materials_postfx(
        modules: &[(String, String)],
        entry: &str,
        project_root: Option<PathBuf>,
        module_directory: &Path,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        Self::load_a2r_inner(
            modules,
            entry,
            project_root,
            AssetProfile::PostFx,
            module_directory,
            pixels,
            default_eye,
            default_vp,
        )
    }

    #[cfg(windows)]
    #[allow(clippy::too_many_arguments)]
    fn prepare_ac_inner(
        modules: &[(String, String)],
        entry: &str,
        project_root: Option<PathBuf>,
        profile: AssetProfile,
        module_output: &Path,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let module =
            AcAssetModule::build_with_profile(modules.to_vec(), entry, module_output, profile)
                .map_err(|error| error.to_string())?;
        Self::from_ac(module, project_root, pixels, default_eye, default_vp)
    }

    #[cfg(windows)]
    #[allow(clippy::too_many_arguments)]
    fn load_ac_inner(
        modules: &[(String, String)],
        entry: &str,
        project_root: Option<PathBuf>,
        profile: AssetProfile,
        module_directory: &Path,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let module =
            AcAssetModule::load_with_profile(modules.to_vec(), entry, module_directory, profile)
                .map_err(|error| error.to_string())?;
        Self::from_ac(module, project_root, pixels, default_eye, default_vp)
    }

    #[cfg(windows)]
    fn from_ac(
        module: Rc<AcAssetModule>,
        project_root: Option<PathBuf>,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let session = if matches!(module.profile, AssetProfile::PostFx) {
            AgeSession::open_materials_postfx_modules(&module.sources, &module.entry)
        } else {
            AgeSession::open_lighting_env_modules(&module.sources, &module.entry)
        }
        .map_err(join)?;
        let guest = AcAssetGuest::open(module, Path::new("."), &session.compiled().description)
            .map_err(|error| error.to_string())?;
        let current = project_ac(
            session.compiled(),
            &guest.state(),
            None,
            project_root.as_deref(),
            pixels,
            default_eye,
            default_vp,
        )?;
        Ok(Self {
            session,
            ac: Some(guest),
            a2r: None,
            project_root,
            current,
            interaction: None,
            wave2_life_ticks: false,
            wave2_effects: None,
        })
    }

    #[cfg(windows)]
    #[allow(clippy::too_many_arguments)]
    fn prepare_a2r_inner(
        modules: &[(String, String)],
        entry: &str,
        project_root: Option<PathBuf>,
        profile: AssetProfile,
        module_output: &Path,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let module = A2rAssetModule::build(modules.to_vec(), entry, module_output, profile)?;
        Self::from_a2r(module, project_root, pixels, default_eye, default_vp)
    }

    #[cfg(windows)]
    #[allow(clippy::too_many_arguments)]
    fn load_a2r_inner(
        modules: &[(String, String)],
        entry: &str,
        project_root: Option<PathBuf>,
        profile: AssetProfile,
        module_directory: &Path,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let module = A2rAssetModule::load(modules.to_vec(), entry, module_directory, profile)?;
        Self::from_a2r(module, project_root, pixels, default_eye, default_vp)
    }

    #[cfg(windows)]
    fn from_a2r(
        module: Rc<A2rAssetModule>,
        project_root: Option<PathBuf>,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let session = if matches!(module.profile, AssetProfile::PostFx) {
            AgeSession::open_materials_postfx_modules(&module.sources, &module.entry)
        } else {
            AgeSession::open_lighting_env_modules(&module.sources, &module.entry)
        }
        .map_err(join)?;
        let guest = A2rAssetGuest::open(module, Path::new("."))?;
        let current = project_a2r(
            session.compiled(),
            &guest,
            None,
            project_root.as_deref(),
            pixels,
            default_eye,
            default_vp,
        )?;
        Ok(Self {
            session,
            ac: None,
            a2r: Some(guest),
            project_root,
            current,
            interaction: None,
            wave2_life_ticks: false,
            wave2_effects: None,
        })
    }

    pub fn mount(
        self,
        runtime: &mut SurfaceRuntime,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<LightingEnvSession, String> {
        let Self {
            session,
            #[cfg(windows)]
            ac,
            #[cfg(windows)]
            a2r,
            project_root,
            current,
            interaction,
            wave2_life_ticks,
            wave2_effects,
        } = self;
        let mut current = current;
        let (wave2, physics, effects) = wave2::initialize(
            &session,
            interaction.as_ref(),
            &mut current,
            project_root.as_deref(),
            wave2_life_ticks,
            wave2_effects,
        )?;
        let gpu = runtime.gpu();
        let device = gpu.token().ordinal;

        let mut store = MeshStore::default();
        let before_rewrites = store.uploads.snapshot().buffer_rewrites;
        for (model, index, needs_uv) in current.models.values() {
            if *needs_uv {
                store
                    .get_or_upload_scene_with_uv(gpu, model, *index)
                    .map_err(|error| error.to_string())?;
            } else {
                store
                    .get_or_upload_scene(gpu, model, *index)
                    .map_err(|error| error.to_string())?;
            }
        }
        let after_rewrites = store.uploads.snapshot().buffer_rewrites;
        let mesh_uploads = (after_rewrites.saturating_sub(before_rewrites) / 2) as u64;

        let mut mesh = MeshPipeline::new_scene(gpu, OffscreenTarget::FORMAT)
            .map_err(|error| error.to_string())?;
        mesh.set_lighting_env_frame(gpu, Some(current.frame.clone()))
            .map_err(|error| error.to_string())?;

        let content = Scene3dContent {
            screen_overlay: None,
            text_overlay: None,
            hud_overlay: None,
            mesh,
            store,
            instances: Vec::new(),
            sky: DEFAULT_SKY,
            view_proj: current.view_proj,
        };
        let surface = runtime
            .add_surface(pixels, SurfaceContent::Scene3d(Box::new(content)))
            .map_err(|error| error.to_string())?;
        let view = match runtime.add_view(surface, true) {
            Ok(view) => view,
            Err(error) => {
                runtime
                    .drop_surface(surface)
                    .map_err(|e| e.to_string())?;
                return Err(error.to_string());
            }
        };

        Ok(LightingEnvSession {
            session,
            #[cfg(windows)]
            ac,
            #[cfg(windows)]
            a2r,
            #[cfg(windows)]
            a2r_messages: Vec::new(),
            surface,
            view,
            generation: 0,
            device,
            elapsed: 0.0,
            mesh_uploads,
            pixels,
            default_eye,
            default_vp,
            project_root,
            current,
            interaction,
            physics,
            effects,
            large_scene: None,
            compute_shader: None,
            advanced_sim: None,
            gaussian_splat: None,
            wave2,
            wave3: None,
            poses: entities::PoseState::default(),
            entity_layer: None,
            follow_target_override: None,
            night_factor: 0.0,
            camera_fov_override: None,
            camera_view_fov_override: None,
            primitive_triplanar_scale: 0.0,
            camera_eye_y_offset: 0.0,
            camera_ots_offset: Vec3::ZERO,
            camera_distance_override: None,
            camera_terrain_clearance: 0.0,
            camera_lateral_offset: 0.0,
            camera_roll_rad: 0.0,
            camera_third_person_dist: None,
            camera_third_person_offset: Vec3::ZERO,
            camera_pose_override: None,
            directional_shadow: None,
            stylized_cel_rim: 0.0,
            pmrem_ibl: false,
            world_weathering: 0.0,
            postfx_override: None,
            dynamic_point_lights: Vec::new(),
            surface_decals: Vec::new(),
            vehicle_handling: None,
        })
    }
}

impl LightingEnvSession {
    pub fn set_node_pose(&mut self, node: &str, pos: Vec3, rot: Quat, scale: Vec3) {
        self.poses.world
            .insert(node.to_owned(), (pos, rot, scale));
    }

    pub fn clear_node_poses(&mut self) {
        self.poses.world.clear();
    }

    pub fn set_view_space_pose(&mut self, node: &str, pos: Vec3, rot: Quat, scale: Vec3) {
        self.poses.view
            .insert(node.to_owned(), (pos, rot, scale));
    }

    pub fn clear_view_space_poses(&mut self) {
        self.poses.view.clear();
    }

    pub fn set_follow_target(&mut self, target: Option<Vec3>) {
        self.follow_target_override = target;
    }

    pub fn set_night_factor(&mut self, factor: f32) {
        self.night_factor = factor.clamp(0.0, 1.0);
    }

    pub fn set_camera_fov_override(&mut self, fov_y_deg: Option<f32>) {
        self.camera_fov_override = fov_y_deg
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(12.0, 110.0));
    }

    pub fn set_camera_eye_y_offset(&mut self, offset: f32) {
        self.camera_eye_y_offset = if offset.is_finite() {
            offset.clamp(-0.8, 0.8)
        } else {
            0.0
        };
    }

    pub fn set_camera_ots_offset(&mut self, offset: Vec3) {
        self.camera_ots_offset = if offset.is_finite() {
            offset.clamp(Vec3::splat(-3.0), Vec3::splat(3.0))
        } else {
            Vec3::ZERO
        };
    }

    pub fn set_camera_distance_override(&mut self, distance: Option<f32>) {
        self.camera_distance_override = distance
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(1.5, 24.0));
    }

    pub fn set_camera_terrain_clearance(&mut self, clearance: f32) {
        self.camera_terrain_clearance = if clearance.is_finite() {
            clearance.clamp(0.0, 3.0)
        } else {
            0.0
        };
    }

    pub fn set_directional_shadow(&mut self, shadow: Option<DirectionalShadowDef>) {
        self.directional_shadow = shadow;
    }

    pub fn set_stylized_cel_rim(&mut self, cel_rim: f32) {
        self.stylized_cel_rim = if cel_rim.is_finite() {
            cel_rim.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn set_pmrem_ibl(&mut self, enabled: bool) {
        self.pmrem_ibl = enabled;
    }

    pub fn set_world_weathering(&mut self, strength: f32) {
        self.world_weathering = if strength.is_finite() {
            strength.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn set_postfx_override(&mut self, postfx: Option<PostFxDef>) {
        self.postfx_override = postfx;
    }

    pub fn set_dynamic_point_lights(&mut self, lights: Vec<PointLightDef>) {
        self.dynamic_point_lights = lights;
    }

    pub fn set_surface_decals(&mut self, mut decals: Vec<SurfaceDecal>) {
        if decals.len() > MAX_SURFACE_DECALS {
            let drain = decals.len() - MAX_SURFACE_DECALS;
            decals.drain(..drain);
        }
        self.surface_decals = decals;
    }

    pub fn set_deform_actor_clip(
        &mut self,
        name: &str,
        clip: Option<&str>,
        blend_to: Option<&str>,
        blend_weight: f32,
        looping: bool,
        reset_time: bool,
    ) -> bool {
        if self.has_entity(name) {
            // The actor viewer requests the same transition each frame. World
            // playback takes a duration, so only start it once per clip change.
            let target = blend_to.or(clip).unwrap_or("");
            let fade = if blend_to.is_some() { 0.18 } else { 0.0 };
            return self.request_entity_clip(name, target, fade, reset_time);
        }
        self.effects
            .as_mut()
            .is_some_and(|e| e.set_actor_clip(name, clip, blend_to, blend_weight, looping, reset_time))
    }

    pub fn set_camera_lateral_offset(&mut self, offset: f32) {
        self.camera_lateral_offset = if offset.is_finite() {
            offset.clamp(-0.85, 0.85)
        } else {
            0.0
        };
    }

    pub fn set_camera_roll_rad(&mut self, roll_rad: f32) {
        self.camera_roll_rad = if roll_rad.is_finite() {
            roll_rad.clamp(-0.35, 0.35)
        } else {
            0.0
        };
    }

    pub fn set_camera_third_person(&mut self, dist: Option<f32>, offset: Vec3) {
        self.camera_third_person_dist = dist
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(1.2, 6.5));
        self.camera_third_person_offset = if offset.is_finite() {
            offset.clamp(Vec3::splat(-2.0), Vec3::splat(2.0))
        } else {
            Vec3::ZERO
        };
    }

    pub fn set_hide_view_space(&mut self, hide: bool) {
        self.poses.hide_view = hide;
    }

    pub fn set_camera_view_fov_override(&mut self, fov_deg: Option<f32>) {
        self.camera_view_fov_override = fov_deg
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(25.0, 110.0));
    }

    pub fn set_primitive_triplanar_scale(&mut self, scale: f32) {
        self.primitive_triplanar_scale = if scale.is_finite() {
            scale.clamp(0.0, 16.0)
        } else {
            0.0
        };
    }

    pub fn set_camera_pose_override(&mut self, pose: Option<(Vec3, Vec3)>) {
        self.camera_pose_override = pose.filter(|(eye, target)| {
            eye.is_finite()
                && target.is_finite()
                && (*target - *eye).length_squared() > 1e-4
        });
    }

    pub fn reset_tactical_overrides(&mut self) {
        self.poses.world.clear();
        self.poses.view.clear();
        self.camera_fov_override = None;
        self.camera_view_fov_override = None;
        self.camera_eye_y_offset = 0.0;
        self.camera_lateral_offset = 0.0;
        self.camera_roll_rad = 0.0;
        self.camera_third_person_dist = None;
        self.camera_third_person_offset = Vec3::ZERO;
        self.camera_pose_override = None;
        self.poses.hide_view = false;
    }

    pub fn raycast_voxel(
        &self,
        chunk_id: &str,
        origin: Vec3,
        dir: Vec3,
        near: f32,
        far: f32,
    ) -> Option<agp::render3d::voxel::VoxelHit> {
        let ls = self
            .wave3
            .as_ref()
            .map(|w| &w.large_scene)
            .or(self.large_scene.as_ref())?;
        ls.raycast_voxel(chunk_id, origin, dir, near, far)
    }

    pub fn set_voxel(
        &mut self,
        chunk_id: &str,
        x: u32,
        y: u32,
        z: u32,
        block: u8,
    ) -> Result<bool, String> {
        if let Some(w3) = &mut self.wave3 {
            w3.large_scene.set_voxel(chunk_id, x, y, z, block)
        } else if let Some(ls) = &mut self.large_scene {
            ls.set_voxel(chunk_id, x, y, z, block)
        } else {
            Err("set_voxel: no active voxel scene".into())
        }
    }

    pub fn voxel_stats(&self, chunk_id: &str) -> Option<agp::render3d::voxel::VoxelMeshStats> {
        let ls = self
            .wave3
            .as_ref()
            .map(|w| &w.large_scene)
            .or(self.large_scene.as_ref())?;
        ls.voxel_stats(chunk_id)
    }

    pub fn voxel_spec(&self, chunk_id: &str) -> Option<agp::render3d::voxel::VoxelChunkSpec> {
        let ls = self
            .wave3
            .as_ref()
            .map(|w| &w.large_scene)
            .or(self.large_scene.as_ref())?;
        ls.voxel_spec(chunk_id)
    }

    pub fn splat_count(&self, id: &str) -> Option<u32> {
        let gs = self
            .wave3
            .as_ref()
            .map(|w| &w.gaussian_splat)
            .or(self.gaussian_splat.as_ref())?;
        gs.splat_count(id)
    }

    pub fn set_splat_params(
        &mut self,
        id: &str,
        splat_scale: f32,
        opacity_scale: f32,
        sort_mode: &str,
        depth_test: bool,
    ) -> Result<(), String> {
        let gs = self
            .wave3
            .as_mut()
            .map(|w| &mut w.gaussian_splat)
            .or(self.gaussian_splat.as_mut())
            .ok_or_else(|| "set_splat_params: no active splat scene".to_owned())?;
        gs.set_params(id, splat_scale, opacity_scale, sort_mode, depth_test)
    }

    pub fn terrain_height_at(&self, x: f32, z: f32) -> Option<f32> {
        let ls = self
            .wave3
            .as_ref()
            .map(|w| &w.large_scene)
            .or(self.large_scene.as_ref())?;
        ls.terrain_height_at(x, z)
    }

    pub(in crate::lighting_env_scene) fn apply_pose_map(
        dynamic_poses: &BTreeMap<String, (Vec3, Quat, Vec3)>,
        candidate: &mut ProjectedLightingEnv,
    ) {
        if dynamic_poses.is_empty() {
            return;
        }
        for (node_name, &(pos, rot, scale)) in dynamic_poses {
            if let Some(row) = candidate.physics_visuals.get(node_name) {
                let world = Mat4::from_scale_rotation_translation(scale, rot, pos);
                for &(batch_idx, local) in &row.parts {
                    if let Some(batch) = candidate.frame.batches.get_mut(batch_idx) {
                        batch.set_view_space(false);
                        if let Some(item) = batch.items.first_mut() {
                            item.model = world * local;
                        }
                    }
                }
            }
        }
    }

    pub(in crate::lighting_env_scene) fn apply_frame_overrides(
        directional_shadow: Option<DirectionalShadowDef>,
        stylized_cel_rim: f32,
        pmrem_ibl: bool,
        world_weathering: f32,
        camera_view_fov_override: Option<f32>,
        primitive_triplanar_scale: f32,
        postfx_override: Option<PostFxDef>,
        dynamic_point_lights: &[PointLightDef],
        candidate: &mut ProjectedLightingEnv,
    ) {
        candidate.frame.directional_shadow = directional_shadow;
        candidate.frame.stylized_cel_rim = stylized_cel_rim;
        candidate.frame.pmrem_ibl = pmrem_ibl;
        candidate.frame.world_weathering = world_weathering;
        if primitive_triplanar_scale > 0.0 {
            for &b_idx in &candidate.triplanar_eligible {
                if let Some(batch) = candidate.frame.batches.get_mut(b_idx) {
                    for item in &mut batch.items {
                        item.triplanar_scale = primitive_triplanar_scale;
                    }
                }
            }
        }
        if let (Some(vfov), Projection::Perspective { aspect, .. }) =
            (camera_view_fov_override, candidate.camera.projection)
        {
            let view_cam = Camera3d {
                eye: candidate.camera.eye,
                target: candidate.camera.target,
                up: candidate.camera.up,
                projection: Projection::Perspective {
                    fov_y_deg: vfov,
                    aspect,
                    near: 0.04,
                    far: 25.0,
                },
            };
            candidate.frame.view_vp = Some(view_cam.view_proj());
        } else {
            candidate.frame.view_vp = None;
        }
        if pmrem_ibl && candidate.frame.env.is_none() {
            if let Ok(env) = EnvLightDef::admit(
                "sky",
                0.65,
                [0.42, 0.62, 0.90],
                [0.80, 0.70, 0.56],
                [0.28, 0.22, 0.16],
            ) {
                candidate.frame.env = Some(env);
            }
        }
        if let Some(pf) = postfx_override {
            candidate.frame.postfx = Some(pf);
        }
        for &pl in dynamic_point_lights {
            if candidate.frame.points.len() >= MAX_POINT_LIGHTS {
                break;
            }
            candidate.frame.points.push(pl);
        }
    }

    pub(in crate::lighting_env_scene) fn apply_surface_decals(
        decals: &[SurfaceDecal],
        candidate: &mut ProjectedLightingEnv,
    ) {
        if decals.is_empty() {
            if let Some(start) = candidate.decal_batch_start.take() {
                let _ = candidate.frame.replace_batch_suffix(start, Vec::new());
            }
            return;
        }
        let assets = decal_assets();
        let mesh = &assets.plane;
        let mesh_key = (
            mesh.source_sha256.clone(),
            format!("{}#uv", mesh.meshes[0].name),
        );
        candidate
            .models
            .entry(mesh_key.clone())
            .or_insert_with(|| (Arc::clone(mesh), 0, true));

        let mut bullet_items = Vec::new();
        let mut scorch_items = Vec::new();
        for decal in decals.iter().take(MAX_SURFACE_DECALS) {
            if !decal.position.is_finite()
                || !decal.normal.is_finite()
                || !decal.size.is_finite()
                || !decal.rotation.is_finite()
                || !decal.alpha.is_finite()
            {
                continue;
            }
            let n = decal.normal.normalize_or_zero();
            if n.length_squared() < 0.5 {
                continue;
            }
            let size = decal.size.clamp(0.04, 8.0);
            let alpha = decal.alpha.clamp(0.0, 1.0);
            let align = if n.dot(Vec3::Z) < -0.999 {
                Quat::from_rotation_y(std::f32::consts::PI)
            } else {
                Quat::from_rotation_arc(Vec3::Z, n)
            };
            let rot = align * Quat::from_rotation_z(decal.rotation);
            let pos = decal.position + n * 0.012;
            let model = Mat4::from_scale_rotation_translation(Vec3::new(size, size, 1.0), rot, pos);
            let Ok(item) = InstancedLitItem::admit(model, [1.0, 1.0, 1.0, alpha], 0.0, 0.92, [0.0; 3]) else {
                continue;
            };
            match decal.kind {
                SurfaceDecalKind::BulletHole => bullet_items.push(item),
                SurfaceDecalKind::BlastScorch => scorch_items.push(item),
            }
        }

        let mut batches = Vec::new();
        if !bullet_items.is_empty() {
            if let Ok(batch) = InstancedLitBatch::admit(mesh_key.clone(), bullet_items) {
                batches.push(batch.with_material(true, BlendMode::Normal, assets.bullet_maps.clone()));
            }
        }
        if !scorch_items.is_empty() {
            if let Ok(batch) = InstancedLitBatch::admit(mesh_key, scorch_items) {
                batches.push(batch.with_material(true, BlendMode::Normal, assets.scorch_maps.clone()));
            }
        }
        let start = candidate
            .decal_batch_start
            .unwrap_or(candidate.frame.batches.len());
        if candidate.frame.replace_batch_suffix(start, batches).is_ok() {
            candidate.decal_batch_start = Some(start);
        }
    }

    pub(in crate::lighting_env_scene) fn apply_view_space_pose_map(
        view_space_poses: &BTreeMap<String, (Vec3, Quat, Vec3)>,
        candidate: &mut ProjectedLightingEnv,
    ) {
        if view_space_poses.is_empty() {
            return;
        }
        let cam_to_world = candidate.camera_to_world();
        for (node_name, &(pos, rot, scale)) in view_space_poses {
            if let Some(row) = candidate.physics_visuals.get(node_name) {
                let vm_world = cam_to_world * Mat4::from_scale_rotation_translation(scale, rot, pos);
                for &(batch_idx, local) in &row.parts {
                    if let Some(batch) = candidate.frame.batches.get_mut(batch_idx) {
                        batch.set_view_space(true);
                        if let Some(item) = batch.items.first_mut() {
                            item.model = vm_world * local;
                        }
                    }
                }
            }
        }
    }

    pub fn mount_interaction_camera(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        project_root: PathBuf,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let session = AgeSession::open_interaction_camera_modules(modules, entry).map_err(join)?;
        let interaction = InteractionProfile::open(session.compiled(), modules, session.scene_capabilities())?;
        let current = project_interaction(
            &interaction, session.compiled(), None, Some(&project_root), pixels,
            default_eye, default_vp, None,
        )?;
        PreparedLightingEnv {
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
        .mount(runtime, pixels, default_eye, default_vp)
    }

    pub fn mount(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        Self::mount_inner(
            runtime,
            modules,
            entry,
            None,
            false,
            pixels,
            default_eye,
            default_vp,
        )
    }

    pub fn mount_materials_postfx(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        project_root: Option<PathBuf>,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        Self::mount_inner(
            runtime,
            modules,
            entry,
            project_root,
            true,
            pixels,
            default_eye,
            default_vp,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn mount_inner(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        project_root: Option<PathBuf>,
        with_postfx_cap: bool,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let session = if with_postfx_cap {
            AgeSession::open_materials_postfx_modules(modules, entry).map_err(join)?
        } else {
            AgeSession::open_lighting_env_modules(modules, entry).map_err(join)?
        };
        let current = project(
            session.compiled(),
            None,
            project_root.as_deref(),
            pixels,
            default_eye,
            default_vp,
        )?;
        PreparedLightingEnv {
            session,
            #[cfg(windows)]
            ac: None,
            #[cfg(windows)]
            a2r: None,
            project_root,
            current,
            interaction: None,
            wave2_life_ticks: false,
            wave2_effects: None,
        }
        .mount(runtime, pixels, default_eye, default_vp)
    }

    pub fn backend(&self) -> &'static str {
        #[cfg(windows)]
        if self.a2r.is_some() {
            return "a2r";
        }
        #[cfg(windows)]
        if self.ac.is_some() {
            return "ac";
        }
        "av"
    }

    pub fn module_sha256(&self) -> Option<&str> {
        #[cfg(windows)]
        if let Some(guest) = &self.a2r {
            return Some(guest.module_sha256());
        }
        #[cfg(windows)]
        if let Some(guest) = &self.ac {
            return Some(guest.module_sha256());
        }
        None
    }

    pub fn surface(&self) -> SurfaceId {
        self.surface
    }

    pub fn view(&self) -> ViewId {
        self.view
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn mesh_uploads(&self) -> u64 {
        self.mesh_uploads
    }

    pub fn elapsed(&self) -> f32 {
        self.elapsed
    }

    pub fn pixels(&self) -> [f32; 2] {
        self.pixels
    }

    pub fn current_frame(&self) -> &LightingEnvFrame {
        self.entity_layer.as_ref().map_or(&self.current.frame, |layer| &layer.presented)
    }

    pub fn stats(&self, runtime: &SurfaceRuntime) -> Option<Render3dStats> {
        runtime.last_scene_stats(self.surface)
    }

    pub fn send(&mut self, runtime: &mut SurfaceRuntime, message: &str) -> Result<(), String> {
        if self.wave3.is_some() {
            if matches!(message, "Restart" | ".Restart") {
                return self.reset_wave3(runtime);
            }
            return self.step_wave3(
                runtime,
                0.0,
                CameraControlInput::default(),
                None,
                &[message],
                None,
            );
        }
        if self.wave2.is_some() {
            if matches!(message, "Restart" | ".Restart") {
                return self.reset_wave2(runtime);
            }
            return self.step_wave2(
                runtime,
                wave2::Wave2Input {
                    messages: &[message],
                    ..Default::default()
                },
            );
        }
        if self.physics.is_some() && matches!(message, "Restart" | ".Restart") {
            return self.reset_physics(runtime);
        }
        if self.effects.is_some() && matches!(message, "Restart" | ".Restart") {
            return self.reset_effects(runtime);
        }
        if self.advanced_sim.is_some() && matches!(message, "Restart" | ".Restart") {
            return self.reset_advanced_sim(runtime);
        }
        if self.gaussian_splat.is_some() && matches!(message, "Restart" | ".Restart") {
            return self.reset_gaussian_splat(runtime);
        }
        if self.compute_shader.is_some() && matches!(message, "Restart" | ".Restart") {
            return self.reset_compute_shader(runtime);
        }
        if self.large_scene.is_some() && matches!(message, "Restart" | ".Restart") {
            return self.reset_large_scene(runtime);
        }
        if self.interaction.as_ref().is_some_and(|profile| profile.events.is_some()) {
            return self.dispatch_interaction(runtime, 0.0, |events, limits| events.send(message, limits));
        }
        #[cfg(windows)]
        let next = self.next_generation(runtime)?;
        #[cfg(windows)]
        let elapsed = self.elapsed;
        #[cfg(windows)]
        let time_override = (elapsed > 0.0).then_some(elapsed);
        #[cfg(windows)]
        let pixels = self.pixels;
        #[cfg(windows)]
        let default_eye = self.default_eye;
        #[cfg(windows)]
        let default_vp = self.default_vp;
        #[cfg(windows)]
        if let Some(guest) = &mut self.ac {
            let compiled = self.session.compiled();
            let root = self.project_root.as_deref();
            let candidate = guest
                .send(message, |state| {
                    project_ac(compiled, &state, time_override, root, pixels, default_eye, default_vp)
                        .map_err(ac_error)
                })
                .map_err(|error| error.to_string())?;
            let uploads = publish(
                runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, self.elapsed,
            )?;
            self.current = candidate;
            self.mesh_uploads += uploads;
            self.generation = next;
            return Ok(());
        }
        #[cfg(windows)]
        if let Some(guest) = &self.a2r {
            let compiled = self.session.compiled();
            let root = self.project_root.as_deref();
            let mut candidate_guest = guest.reopen(Path::new("."))?;
            replay_a2r_messages(&mut candidate_guest, &self.a2r_messages)?;
            candidate_guest
                .dispatch_message(message)
                .map_err(|error| error.to_string())?;
            let candidate = project_a2r(
                compiled,
                &candidate_guest,
                time_override,
                root,
                pixels,
                default_eye,
                default_vp,
            )?;
            let uploads = publish(
                runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, self.elapsed,
            )?;
            self.a2r = Some(candidate_guest);
            self.a2r_messages.push(message.to_owned());
            self.current = candidate;
            self.mesh_uploads += uploads;
            self.generation = next;
            return Ok(());
        }
        self.dispatch_av(runtime, vec![ScenarioOp::Send { instance: 0, msg: message.into() }], 0.0)
    }

    pub fn advance(&mut self, runtime: &mut SurfaceRuntime, seconds: f32) -> Result<(), String> {
        self.tick(runtime, seconds)
    }

    pub fn step(&mut self, runtime: &mut SurfaceRuntime, seconds: f32) -> Result<(), String> {
        self.tick(runtime, seconds)
    }

    /// Dispatch a batch of messages and advance elapsed time with a single projection/publish pass.
    pub fn step_with_messages(
        &mut self,
        runtime: &mut SurfaceRuntime,
        messages: &[&str],
        seconds: f32,
    ) -> Result<(), String> {
        if messages.is_empty() {
            return self.tick(runtime, seconds);
        }
        if self.wave3.is_some() {
            return self.step_wave3(
                runtime,
                seconds,
                CameraControlInput::default(),
                None,
                messages,
                None,
            );
        }
        if self.wave2.is_some() {
            return self.step_wave2(
                runtime,
                wave2::Wave2Input {
                    messages,
                    seconds,
                    ..Default::default()
                },
            );
        }
        if self.interaction.as_ref().is_some_and(|profile| profile.events.is_some()) {
            return self.dispatch_interaction(runtime, seconds, |events, limits| {
                messages.iter().try_for_each(|message| events.send(message, limits))
            });
        }
        #[cfg(windows)]
        let next = self.next_generation(runtime)?;
        if !seconds.is_finite() || seconds < 0.0 {
            return Err("invalid: lighting-env tick seconds must be finite and non-negative".into());
        }
        let next_elapsed = self.elapsed + seconds;
        if !next_elapsed.is_finite() {
            return Err("invalid: lighting-env elapsed time overflow".into());
        }
        #[cfg(windows)]
        let time_override = (next_elapsed > 0.0).then_some(next_elapsed);
        #[cfg(windows)]
        let pixels = self.pixels;
        #[cfg(windows)]
        let default_eye = self.default_eye;
        #[cfg(windows)]
        let default_vp = self.default_vp;
        #[cfg(windows)]
        if let Some(guest) = &mut self.ac {
            let compiled = self.session.compiled();
            let root = self.project_root.as_deref();
            for msg in &messages[..messages.len() - 1] {
                guest
                    .send(msg, |_| Ok(()))
                    .map_err(|error| error.to_string())?;
            }
            let last = messages[messages.len() - 1];
            let candidate = guest
                .send(last, |state| {
                    project_ac(compiled, &state, time_override, root, pixels, default_eye, default_vp)
                        .map_err(ac_error)
                })
                .map_err(|error| error.to_string())?;
            let uploads = publish(
                runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, next_elapsed,
            )?;
            self.current = candidate;
            self.elapsed = next_elapsed;
            self.mesh_uploads += uploads;
            self.generation = next;
            return Ok(());
        }
        #[cfg(windows)]
        if let Some(guest) = &self.a2r {
            let compiled = self.session.compiled();
            let root = self.project_root.as_deref();
            let mut candidate_guest = guest.reopen(Path::new("."))?;
            replay_a2r_messages(&mut candidate_guest, &self.a2r_messages)?;
            for msg in messages {
                candidate_guest
                    .dispatch_message(msg)
                    .map_err(|error| error.to_string())?;
            }
            let candidate = project_a2r(
                compiled,
                &candidate_guest,
                time_override,
                root,
                pixels,
                default_eye,
                default_vp,
            )?;
            let uploads = publish(
                runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, next_elapsed,
            )?;
            self.a2r = Some(candidate_guest);
            self.a2r_messages
                .extend(messages.iter().map(|s| (*s).to_owned()));
            self.current = candidate;
            self.elapsed = next_elapsed;
            self.mesh_uploads += uploads;
            self.generation = next;
            return Ok(());
        }
        let ops: Vec<ScenarioOp> = messages
            .iter()
            .map(|msg| ScenarioOp::Send {
                instance: 0,
                msg: (*msg).into(),
            })
            .collect();
        self.dispatch_av(runtime, ops, seconds)
    }

    fn dispatch_av(
        &mut self,
        runtime: &mut SurfaceRuntime,
        ops: Vec<ScenarioOp>,
        seconds: f32,
    ) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        let next_elapsed = self.elapsed + seconds;
        let time_override = (next_elapsed > 0.0).then_some(next_elapsed);
        let root = self.project_root.as_deref();
        let (_, (projected, uploads)) = self
            .session
            .schedule_checked(ops, |compiled| {
                let mut candidate = project(
                    compiled, time_override, root, self.pixels, self.default_eye, self.default_vp,
                ).map_err(|e| vec![e])?;
                candidate.advance_camera(&self.current, CameraControlInput::default(), seconds)
                    .map_err(|e| vec![e])?;
                let uploads = publish(
                    runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, next_elapsed,
                ).map_err(|e| vec![e])?;
                Ok((candidate, uploads))
            })
            .map_err(join)?;
        self.current = projected;
        self.elapsed = next_elapsed;
        self.mesh_uploads += uploads;
        self.generation = next;
        Ok(())
    }

    fn dispatch_interaction(
        &mut self,
        runtime: &mut SurfaceRuntime,
        seconds: f32,
        dispatch: impl FnOnce(&InteractionEventSession, &ExecLimits) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.physics.is_some() {
            return self.step_physics(runtime, seconds, CameraControlInput::default(), &[], Some(Box::new(dispatch)));
        }
        if self.effects.is_some() {
            return self.step_effects(runtime, seconds, CameraControlInput::default(), None, Some(Box::new(dispatch)));
        }
        if self.wave3.is_some() {
            return self.step_wave3(runtime, seconds, CameraControlInput::default(), None, &[], Some(Box::new(dispatch)));
        }
        if self.advanced_sim.is_some() {
            return self.step_advanced_sim(runtime, seconds, CameraControlInput::default(), None, Some(Box::new(dispatch)));
        }
        if self.gaussian_splat.is_some() {
            return self.step_gaussian_splat(runtime, seconds, CameraControlInput::default(), None, Some(Box::new(dispatch)));
        }
        if self.compute_shader.is_some() {
            return self.step_compute_shader(runtime, seconds, CameraControlInput::default(), None, Some(Box::new(dispatch)));
        }
        if self.large_scene.is_some() {
            return self.step_large_scene(runtime, seconds, CameraControlInput::default(), None, Some(Box::new(dispatch)));
        }
        let next = self.next_generation(runtime)?;
        let next_elapsed = self.elapsed + seconds;
        if !seconds.is_finite() || seconds < 0.0 || !next_elapsed.is_finite() {
            return Err("interaction-camera: invalid tick duration".into());
        }
        let profile = self.interaction.as_ref().ok_or("missing interaction profile")?;
        let events = profile.events.as_ref().ok_or("missing interaction event session")?;
        let limits = ExecLimits::default();
        let (candidate, uploads) = events.transaction(&limits, || {
            dispatch(events, &limits)?;
            let mut candidate = project_interaction(
                profile, self.session.compiled(), (next_elapsed > 0.0).then_some(next_elapsed),
                self.project_root.as_deref(), self.pixels, self.default_eye, self.default_vp,
                Some(&self.current),
            )?;
            candidate.advance_camera(&self.current, CameraControlInput::default(), seconds)?;
            let uploads = publish(
                runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, next_elapsed,
            )?;
            Ok((candidate, uploads))
        })?;
        self.current = candidate;
        self.elapsed = next_elapsed;
        self.mesh_uploads += uploads;
        self.generation = next;
        Ok(())
    }

    /// Reconfigure the target size and projection aspect without losing elapsed simulation time or state.
    pub fn resize(&mut self, runtime: &mut SurfaceRuntime, pixels: [f32; 2]) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        if !pixels.iter().all(|v| v.is_finite() && *v >= 1.0) {
            return Err("invalid: lighting-env resize dimensions must be finite and >= 1.0".into());
        }
        if self.pixels == pixels {
            return Ok(());
        }
        let next_vp = if self.interaction.is_some() {
            let [old_width, old_height] = self.pixels.map(f32::round);
            let [width, height] = pixels.map(f32::round);
            let x_scale = (old_width / old_height) / (width / height);
            Mat4::from_scale(Vec3::new(x_scale, 1.0, 1.0)) * self.default_vp
        } else {
            Camera3d {
                eye: self.default_eye,
                target: Vec3::ZERO,
                up: Vec3::Y,
                projection: Projection::Perspective {
                    fov_y_deg: 45.0,
                    aspect: pixels[0] / pixels[1],
                    near: 0.1,
                    far: 200.0,
                },
            }
            .view_proj()
        };
        let time_override = (self.elapsed > 0.0).then_some(self.elapsed);
        let mut candidate = self.project_for(time_override, pixels, next_vp)?;
        if let Some(physics) = &self.physics {
            physics.synchronize(&mut candidate)?;
        }
        if let Some(effects) = &self.effects {
            effects.synchronize(&mut candidate)?;
        }
        candidate.advance_camera(&self.current, CameraControlInput::default(), 0.0)?;
        if let Some(wave3) = &mut self.wave3 {
            wave3.synchronize(&mut candidate, self.elapsed, 0.0, pixels)?;
        }
        if let Some(advanced_sim) = &mut self.advanced_sim {
            advanced_sim.synchronize(&mut candidate, self.elapsed, 0.0, pixels)?;
        }
        if let Some(gaussian_splat) = &mut self.gaussian_splat {
            gaussian_splat.synchronize(&mut candidate, self.elapsed, 0.0, pixels)?;
        }
        if let Some(compute_shader) = &mut self.compute_shader {
            compute_shader.synchronize(&mut candidate, self.elapsed, 0.0, pixels)?;
        }
        if let Some(large_scene) = &mut self.large_scene {
            large_scene.synchronize(&mut candidate, self.elapsed, pixels)?;
        }
        runtime
            .resize_surface(self.surface, pixels)
            .map_err(|error| error.to_string())?;
        let uploads = match publish(
            runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, self.elapsed,
        ) {
            Ok(uploads) => uploads,
            Err(error) => {
                runtime.resize_surface(self.surface, self.pixels)
                    .map_err(|restore| format!("{error}\nlighting-env.resize-restore: {restore}"))?;
                return Err(error);
            }
        };
        self.pixels = pixels;
        self.default_vp = next_vp;
        self.current = candidate;
        self.mesh_uploads += uploads;
        self.generation = next;
        Ok(())
    }

    /// Reset simulation clock (`t = 0.0`) while keeping current scene surface mounted.
    pub fn reset_elapsed(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
        if let Some(layer) = &mut self.entity_layer {
            layer.reset()?;
        }
        self.reset_tactical_overrides();
        if self.wave3.is_some() {
            return self.reset_wave3(runtime);
        }
        if self.wave2.is_some() {
            return self.reset_wave2(runtime);
        }
        if self.physics.is_some() {
            return self.reset_physics(runtime);
        }
        if self.effects.is_some() {
            return self.reset_effects(runtime);
        }
        if self.advanced_sim.is_some() {
            return self.reset_advanced_sim(runtime);
        }
        if self.gaussian_splat.is_some() {
            return self.reset_gaussian_splat(runtime);
        }
        if self.compute_shader.is_some() {
            return self.reset_compute_shader(runtime);
        }
        if self.large_scene.is_some() {
            return self.reset_large_scene(runtime);
        }
        let next = self.next_generation(runtime)?;
        let mut candidate = self.project_for(None, self.pixels, self.default_vp)?;
        candidate.advance_camera(&self.current, CameraControlInput::default(), 0.0)?;
        let uploads = publish(
            runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, 0.0,
        )?;
        self.current = candidate;
        self.elapsed = 0.0;
        self.mesh_uploads += uploads;
        self.generation = next;
        Ok(())
    }

    fn project_for(
        &self,
        time_override: Option<f32>,
        pixels: [f32; 2],
        default_vp: Mat4,
    ) -> Result<ProjectedLightingEnv, String> {
        if self.wave2.is_some() || self.wave3.is_some() {
            return self.project_wave2(time_override, pixels, default_vp);
        }
        if let Some(profile) = &self.interaction {
            return project_interaction(
                profile, self.session.compiled(), time_override, self.project_root.as_deref(),
                pixels, self.default_eye, default_vp, Some(&self.current),
            );
        }
        #[cfg(windows)]
        if let Some(guest) = &self.ac {
            return project_ac(
                self.session.compiled(),
                &guest.state(),
                time_override,
                self.project_root.as_deref(),
                pixels,
                self.default_eye,
                default_vp,
            );
        } else if let Some(guest) = &self.a2r {
            return project_a2r(
                self.session.compiled(),
                guest,
                time_override,
                self.project_root.as_deref(),
                pixels,
                self.default_eye,
                default_vp,
            );
        }
        project(
            self.session.compiled(),
            time_override,
            self.project_root.as_deref(),
            pixels,
            self.default_eye,
            default_vp,
        )
    }

    fn tick(&mut self, runtime: &mut SurfaceRuntime, seconds: f32) -> Result<(), String> {
        self.step_camera(runtime, seconds, CameraControlInput::default())
    }

    pub fn step_camera(
        &mut self,
        runtime: &mut SurfaceRuntime,
        seconds: f32,
        input: CameraControlInput,
    ) -> Result<(), String> {
        if self.wave3.is_some() {
            return self.step_wave3(runtime, seconds, input, None, &[], None);
        }
        if self.wave2.is_some() {
            return self.step_wave2(
                runtime,
                wave2::Wave2Input {
                    seconds,
                    camera: input,
                    ..Default::default()
                },
            );
        }
        if self.physics.is_some() {
            return self.step_physics(runtime, seconds, input, &[], None);
        }
        if self.effects.is_some() {
            return self.step_effects(runtime, seconds, input, None, None);
        }
        if self.advanced_sim.is_some() {
            return self.step_advanced_sim(runtime, seconds, input, None, None);
        }
        if self.gaussian_splat.is_some() {
            return self.step_gaussian_splat(runtime, seconds, input, None, None);
        }
        if self.compute_shader.is_some() {
            return self.step_compute_shader(runtime, seconds, input, None, None);
        }
        if self.large_scene.is_some() {
            return self.step_large_scene(runtime, seconds, input, None, None);
        }
        let next = self.next_generation(runtime)?;
        if !seconds.is_finite() || seconds < 0.0 {
            return Err("invalid: lighting-env tick seconds must be finite and non-negative".into());
        }
        if seconds == 0.0 && input == CameraControlInput::default() && self.entity_layer.is_none() {
            return Ok(());
        }
        let next_elapsed = self.elapsed + seconds;
        if !next_elapsed.is_finite() {
            return Err("invalid: lighting-env elapsed time overflow".into());
        }
        let mut candidate = if self.current.controller.is_some() && !self.current.time_varying {
            self.current.clone()
        } else {
            self.project_for((next_elapsed > 0.0).then_some(next_elapsed), self.pixels, self.default_vp)?
        };
        candidate.advance_camera(&self.current, input, seconds)?;
        let uploads = publish(
            runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, next_elapsed,
        )?;
        self.current = candidate;
        self.elapsed = next_elapsed;
        self.mesh_uploads += uploads;
        self.generation = next;
        Ok(())
    }

    pub fn stage_update(
        &self,
        modules: &[(String, String)],
        entry: &str,
    ) -> Result<LightingEnvCandidate, String> {
        if self.session.is_stopped() {
            return Err("lighting-env.stopped: this scene is closed".into());
        }
        #[cfg(windows)]
        if self.ac.is_some() || self.a2r.is_some() {
            return Err("lighting-env.native: stage_update requires AV session".into());
        }
        let compiled = self.session.stage_modules(modules, entry).map_err(join)?;
        let replacement = !self.session.has_module_set(modules, entry);
        let time_override = (self.elapsed > 0.0 && !(replacement && (self.physics.is_some() || self.effects.is_some()))).then_some(self.elapsed);
        let interaction = if self.interaction.is_some() && replacement {
            Some(InteractionProfile::open(&compiled, modules, self.session.scene_capabilities())?)
        } else {
            None
        };
        let mut projected = if let Some(profile) = interaction.as_ref().or(self.interaction.as_ref()) {
            project_interaction(
                profile, &compiled, time_override, self.project_root.as_deref(),
                self.pixels, self.default_eye, self.default_vp, None,
            )?
        } else {
            project(
                &compiled, time_override, self.project_root.as_deref(), self.pixels,
                self.default_eye, self.default_vp,
            )?
        };
        let physics = if let Some(physical) = &self.physics {
            if let Some(profile) = &interaction {
                Some(PhysicsScene::from_projected(&compiled, profile.component, &mut projected)?)
            } else {
                physical.synchronize(&mut projected)?;
                None
            }
        } else {
            None
        };
        let effects = if let Some(installed) = &self.effects {
            if replacement {
                Some(EffectsScene::from_projected(&mut projected, self.project_root.as_deref())?)
            } else {
                installed.synchronize(&mut projected)?;
                None
            }
        } else {
            None
        };
        projected.advance_camera(&self.current, CameraControlInput::default(), 0.0)?;
        Ok(LightingEnvCandidate {
            owner: self.session.pid(),
            generation: self.generation,
            modules: modules.to_vec(),
            entry: entry.to_owned(),
            compiled,
            projected,
            interaction,
            physics,
            effects,
        })
    }

    pub fn publish_update(
        &mut self,
        runtime: &mut SurfaceRuntime,
        candidate: LightingEnvCandidate,
    ) -> Result<(), String> {
        if candidate.owner != self.session.pid() || candidate.generation != self.generation {
            return Err("lighting-env.stale-candidate: owner or generation changed".into());
        }
        let next = self.next_generation(runtime)?;
        let publish_time = if candidate.physics.is_some() || candidate.effects.is_some() {
            0.0
        } else {
            self.elapsed
        };
        let uploads = publish(
            runtime, self.surface, &candidate.projected, &mut self.entity_layer, &self.poses, publish_time,
        )?;
        self.session
            .commit_modules(candidate.modules, candidate.entry, candidate.compiled)
            .map_err(join)?;
        self.current = candidate.projected;
        if let Some(interaction) = candidate.interaction {
            self.interaction = Some(interaction);
        }
        if let Some(physics) = candidate.physics {
            self.physics = Some(physics);
            self.elapsed = 0.0;
        }
        if let Some(effects) = candidate.effects {
            self.effects = Some(effects);
            self.elapsed = 0.0;
        }
        self.mesh_uploads += uploads;
        self.generation = next;
        Ok(())
    }

    pub fn close(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
        self.check_device(runtime)?;
        let release = || {
            runtime
                .drop_viewed_surface(self.view)
                .map_err(|error| error.to_string())
        };
        if self.interaction.is_some() {
            self.session.stop_resident_scene(release)?;
        } else {
            self.session.stop_checked(release)?;
        }
        #[cfg(windows)]
        {
            self.ac = None;
            self.a2r = None;
            self.a2r_messages.clear();
        }
        self.current.models.clear();
        self.entity_layer = None;
        self.current.scene_assets.clear();
        self.current.primitive_cache.clear();
        self.current.texture_cache.clear();
        self.current.picks.clear();
        self.current.physics_visuals.clear();
        self.interaction = None;
        self.physics = None;
        self.effects = None;
        self.current.effect_projection = None;
        self.current.frame.batches.clear();
        self.current.frame.total_instances = 0;
        Ok(())
    }

    fn next_generation(&self, runtime: &SurfaceRuntime) -> Result<u64, String> {
        self.check_device(runtime)?;
        if self.session.is_stopped() {
            return Err("lighting-env.stopped: this scene is closed".into());
        }
        self.generation
            .checked_add(1)
            .ok_or_else(|| "lighting-env.generation: exhausted".into())
    }

    fn check_device(&self, runtime: &SurfaceRuntime) -> Result<(), String> {
        if runtime.gpu().token().ordinal != self.device {
            return Err("lighting-env.device: scene belongs to another device epoch".into());
        }
        Ok(())
    }
}

fn join(errors: Vec<String>) -> String {
    errors.join("\n")
}

fn load_material_image(
    root: Option<&Path>,
    rel: &str,
    srgb: bool,
) -> Result<MaterialImage, String> {
    if rel.is_empty() || rel.starts_with('/') || rel.starts_with('\\') || rel.contains(':') {
        return Err(format!(
            "materials-postfx.path-escape: texture path '{rel}' escapes project root"
        ));
    }
    let rel_path = Path::new(rel);
    if rel_path.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return Err(format!(
            "materials-postfx.path-escape: texture path '{rel}' escapes project root"
        ));
    }
    let root = root.ok_or_else(|| {
        format!("materials-postfx.no-root: missing project root for texture '{rel}'")
    })?;
    let canonical_root = fs::canonicalize(root)
        .map_err(|e| format!("materials-postfx.no-root: {}: {e}", root.display()))?;
    let candidate = canonical_root.join(rel_path);
    let canonical_file = fs::canonicalize(&candidate)
        .map_err(|e| format!("materials-postfx.io: {}: {e}", candidate.display()))?;
    if !canonical_file.starts_with(&canonical_root) {
        return Err(format!(
            "materials-postfx.path-escape: texture path '{rel}' escapes project root"
        ));
    }
    let bytes = fs::read(&canonical_file)
        .map_err(|e| format!("materials-postfx.io: {}: {e}", canonical_file.display()))?;
    MaterialImage::from_png_bytes(&bytes, srgb)
        .map_err(|e| format!("materials-postfx.image: {}: {e}", canonical_file.display()))
}

fn load_material_image_cached(
    cache: &mut BTreeMap<(Option<PathBuf>, String, bool), MaterialImage>,
    root: Option<&Path>,
    rel: &str,
    srgb: bool,
) -> Result<MaterialImage, String> {
    if rel.is_empty() || rel.starts_with('/') || rel.starts_with('\\') || rel.contains(':') {
        return Err(format!(
            "materials-postfx.path-escape: texture path '{rel}' escapes project root"
        ));
    }
    let rel_path = Path::new(rel);
    if rel_path.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return Err(format!(
            "materials-postfx.path-escape: texture path '{rel}' escapes project root"
        ));
    }
    let key = (root.map(Path::to_path_buf), rel.to_owned(), srgb);
    if let Some(cached) = cache.get(&key) {
        return Ok(cached.clone());
    }
    let loaded = load_material_image(root, rel, srgb)?;
    cache.insert(key, loaded.clone());
    Ok(loaded)
}

fn project_material_maps(
    root: Option<&Path>,
    albedo_map: Option<&str>,
    normal_map: Option<&str>,
    roughness_map: Option<&str>,
    metallic_map: Option<&str>,
    emissive_map: Option<&str>,
) -> Result<MaterialMaps, String> {
    let ao_in_roughness_r = roughness_map.is_some_and(|p| p.to_ascii_lowercase().contains("orm"));
    Ok(MaterialMaps {
        albedo: albedo_map
            .map(|p| load_material_image(root, p, true))
            .transpose()?,
        normal: normal_map
            .map(|p| load_material_image(root, p, false))
            .transpose()?,
        roughness: roughness_map
            .map(|p| load_material_image(root, p, false))
            .transpose()?,
        metallic: metallic_map
            .map(|p| load_material_image(root, p, false))
            .transpose()?,
        emissive: emissive_map
            .map(|p| load_material_image(root, p, true))
            .transpose()?,
        ao_in_roughness_r,
    })
}

fn project_material_maps_cached(
    cache: &mut BTreeMap<(Option<PathBuf>, String, bool), MaterialImage>,
    root: Option<&Path>,
    albedo_map: Option<&str>,
    normal_map: Option<&str>,
    roughness_map: Option<&str>,
    metallic_map: Option<&str>,
    emissive_map: Option<&str>,
) -> Result<MaterialMaps, String> {
    let ao_in_roughness_r = roughness_map.is_some_and(|p| p.to_ascii_lowercase().contains("orm"));
    Ok(MaterialMaps {
        albedo: albedo_map
            .map(|p| load_material_image_cached(cache, root, p, true))
            .transpose()?,
        normal: normal_map
            .map(|p| load_material_image_cached(cache, root, p, false))
            .transpose()?,
        roughness: roughness_map
            .map(|p| load_material_image_cached(cache, root, p, false))
            .transpose()?,
        metallic: metallic_map
            .map(|p| load_material_image_cached(cache, root, p, false))
            .transpose()?,
        emissive: emissive_map
            .map(|p| load_material_image_cached(cache, root, p, true))
            .transpose()?,
        ao_in_roughness_r,
    })
}

fn cached_primitive(
    cache: &mut BTreeMap<String, Arc<ModelData>>,
    spec: &agp::render3d::PrimitiveSpec,
) -> Result<Arc<ModelData>, String> {
    let spec_key = format!("{spec:?}");
    if let Some(model) = cache.get(&spec_key) {
        return Ok(Arc::clone(model));
    }
    let model = Arc::new(generate_primitive(spec).map_err(|e| e.to_string())?);
    cache.insert(spec_key, Arc::clone(&model));
    Ok(model)
}

pub(super) fn extract_model_maps(model: &ModelData) -> Result<Vec<MaterialMaps>, String> {
    let admit_opt = |opt: Option<&agp::assets::ImageData>, srgb: bool| -> Result<Option<MaterialImage>, String> {
        opt.map(|image| {
            MaterialImage::admit(image.width, image.height, image.rgba.clone(), srgb)
                .map_err(|error| error.to_string())
        })
        .transpose()
    };
    model
        .meshes
        .iter()
        .map(|mesh| {
            let visual = mesh.visual.as_ref();
            let albedo = admit_opt(visual.and_then(|v| v.image.as_deref()), true)?;
            let normal = admit_opt(visual.and_then(|v| v.normal_image.as_deref()), false)?;
            let mr = admit_opt(
                visual.and_then(|v| v.metallic_roughness_image.as_deref()),
                false,
            )?;
            let ao_in_roughness_r = visual.is_some_and(|v| v.occlusion_in_mr) && mr.is_some();
            let emissive = admit_opt(visual.and_then(|v| v.emissive_image.as_deref()), true)?;
            Ok(MaterialMaps {
                albedo,
                normal,
                roughness: mr.clone(),
                metallic: mr,
                emissive,
                ao_in_roughness_r,
            })
        })
        .collect()
}

#[cfg(windows)]
fn ac_error(detail: String) -> agp::render2d::tilemap::MapError {
    agp::render2d::tilemap::MapError::new("lighting-env.ac", detail)
}

#[cfg(windows)]
fn replay_a2r_messages(guest: &mut A2rAssetGuest, messages: &[String]) -> Result<(), String> {
    for message in messages {
        guest
            .dispatch_message(message)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(windows)]
fn project_ac(
    compiled: &AgePackageCompilation,
    state: &CandidateState<'_>,
    time_override: Option<f32>,
    project_root: Option<&Path>,
    pixels: [f32; 2],
    default_eye: Vec3,
    default_vp: Mat4,
) -> Result<ProjectedLightingEnv, String> {
    let observed = project_lighting_env(
        &compiled.description,
        0,
        time_override,
        |row, attr, axis| state.scene_value(row, attr, axis),
        |row, attr, count, t, width| state.batch_values(row, attr, count, t, width),
    )?
    .ok_or("lighting-env.component: expected at least one lighting-env or procedural element")?;
    build_projected(observed, &[], project_root, pixels, default_eye, default_vp, None, false, None)
}

#[cfg(windows)]
fn project_a2r(
    compiled: &AgePackageCompilation,
    guest: &A2rAssetGuest,
    time_override: Option<f32>,
    project_root: Option<&Path>,
    pixels: [f32; 2],
    default_eye: Vec3,
    default_vp: Mat4,
) -> Result<ProjectedLightingEnv, String> {
    let observed = project_lighting_env(
        &compiled.description,
        0,
        time_override,
        |row, attr, axis| guest.scene_value(row, attr, axis),
        |row, attr, count, t, width| guest.batch_values(row, attr, count, t, width),
    )?
    .ok_or("lighting-env.component: expected at least one lighting-env or procedural element")?;
    build_projected(observed, &[], project_root, pixels, default_eye, default_vp, None, false, None)
}

fn project(
    compiled: &AgePackageCompilation,
    time_override: Option<f32>,
    project_root: Option<&Path>,
    pixels: [f32; 2],
    default_eye: Vec3,
    default_vp: Mat4,
) -> Result<ProjectedLightingEnv, String> {
    let observed: ObservedLightingEnvScene =
        observe_lighting_env(compiled, 0, 0, time_override, &ExecLimits::default())?
            .ok_or("lighting-env.component: expected at least one lighting-env or procedural element")?;
    build_projected(observed, &[], project_root, pixels, default_eye, default_vp, None, false, None)
}

fn project_interaction(
    profile: &InteractionProfile,
    compiled: &AgePackageCompilation,
    time: Option<f32>,
    root: Option<&Path>,
    pixels: [f32; 2],
    default_eye: Vec3,
    default_vp: Mat4,
    previous: Option<&ProjectedLightingEnv>,
) -> Result<ProjectedLightingEnv, String> {
    let limits = ExecLimits::default();
    let index = profile.component;
    let description = &compiled.description;
    let (observed, assets) = if let Some(events) = &profile.events {
        (
            events.project(description, index, time, &limits)?,
            project_interaction_models(description, index, |row, attr, axis| {
                events.read(row, attr, axis, &limits)
            })?,
        )
    } else {
        (
            observe_lighting_env(compiled, index, 0, time, &limits)?,
            observe_interaction_models(compiled, index, &limits)?,
        )
    };
    build_interaction(
        compiled,
        index,
        observed,
        assets,
        root,
        pixels,
        default_eye,
        default_vp,
        previous,
    )
}

fn build_interaction(
    compiled: &AgePackageCompilation,
    index: usize,
    observed: Option<ObservedLightingEnvScene>,
    mut assets: Vec<ObservedInteractionModel3d>,
    root: Option<&Path>,
    pixels: [f32; 2],
    default_eye: Vec3,
    default_vp: Mat4,
    previous: Option<&ProjectedLightingEnv>,
) -> Result<ProjectedLightingEnv, String> {
    let description = &compiled.description;
    let observed =
        observed.ok_or("interaction-camera: view has no lighting or 3D interaction rows")?;
    let effects = project_effects3d(description, index).map(|description| {
        let mut model_rows = Vec::new();
        assets.retain(|row| {
            if description.models.iter().any(|(name, _)| name == &row.name) {
                model_rows.push(row.clone());
                false
            } else {
                true
            }
        });
        EffectsProjection { description, model_rows }
    });
    if let Some(effects) = &effects {
        if let Some(row) = effects.model_rows.iter().find(|row| row.pickable) {
            return Err(format!(
                "deformation.pickable: model {:?} requires a separate pickable primitive",
                row.name,
            ));
        }
        if let Some((body, rigid)) = ace_av::age_package::project_physics3d(description, index)
            .and_then(|world| world.bodies.into_iter().find(|(_, body)| {
                effects.model_rows.iter().any(|row| row.name == body.target_node)
            }))
        {
            return Err(format!(
                "physics.target: body {body:?} cannot bind deformable model {:?}",
                rigid.target_node,
            ));
        }
    }
    build_projected(observed, &assets, root, pixels, default_eye, default_vp, previous, true, effects)
}

fn build_projected(
    observed: ObservedLightingEnvScene,
    assets: &[ObservedInteractionModel3d],
    project_root: Option<&Path>,
    pixels: [f32; 2],
    default_eye: Vec3,
    default_vp: Mat4,
    previous: Option<&ProjectedLightingEnv>,
    record_physics: bool,
    effect_projection: Option<EffectsProjection>,
) -> Result<ProjectedLightingEnv, String> {

    let mut models = BTreeMap::new();
    let mut batches = Vec::new();
    let mut picks = Vec::new();
    let mut positions = BTreeMap::new();
    let mut physics_visuals = BTreeMap::new();
    let mut view_space = Vec::new();
    let mut triplanar_eligible = Vec::new();
    let mut primitive_cache = previous
        .map(|scene| scene.primitive_cache.clone())
        .unwrap_or_default();
    let mut texture_cache = previous
        .map(|scene| scene.texture_cache.clone())
        .unwrap_or_default();
    if let Some(effects) = &effect_projection {
        for model in &effects.model_rows {
            positions.insert(model.name.as_str(), Vec3::from_array(model.position));
        }
    }
    let time_varying = observed.procedural.as_ref().is_some_and(|scene| !scene.instanced.is_empty());

    if let Some(proc_scene) = &observed.procedural {
        for prim in &proc_scene.primitives {
            let spec = spec_from_observed(&prim.spec)?;
            let model = cached_primitive(&mut primitive_cache, &spec)?;
            let maps = project_material_maps_cached(
                &mut texture_cache,
                project_root,
                prim.albedo_map.as_deref(),
                prim.normal_map.as_deref(),
                prim.roughness_map.as_deref(),
                prim.metallic_map.as_deref(),
                prim.emissive_map.as_deref(),
            )?;
            let needs_uv = !maps.is_empty();
            let mesh_name = if needs_uv {
                format!("{}#uv", model.meshes[0].name)
            } else {
                model.meshes[0].name.clone()
            };
            let key = (model.source_sha256.clone(), mesh_name);
            models.entry(key.clone()).or_insert_with(|| (Arc::clone(&model), 0, needs_uv));
            if prim.view_space && prim.pickable {
                return Err(format!("view_space.pickable: primitive {:?} cannot be picked", prim.name));
            }
            if !prim.view_space {
                positions.insert(prim.name.as_str(), Vec3::from_array(prim.position));
            }
            if prim.pickable {
                picks.push(PickBatch { batch: batches.len(), name: prim.name.clone(), instanced: false });
            }

            let rot = Quat::from_euler(
                EulerRot::XYZ,
                prim.rotation[0],
                prim.rotation[1],
                prim.rotation[2],
            );
            let matrix = Mat4::from_scale_rotation_translation(
                Vec3::from_array(prim.scale),
                rot,
                Vec3::from_array(prim.position),
            );
            if prim.view_space {
                view_space.push((batches.len(), matrix, prim.name.clone()));
            } else {
                physics_visuals.insert(prim.name.clone(), VisualRow::single(matrix, vec![(batches.len(), Mat4::IDENTITY)]));
            }
            let item = InstancedLitItem::admit(
                matrix,
                [prim.color[0], prim.color[1], prim.color[2], prim.opacity],
                prim.metallic,
                prim.roughness,
                prim.emissive,
            )
            .and_then(|it| it.with_normal_scale(prim.normal_scale))
            .map_err(|e| e.to_string())?;
            let blending = BlendMode::parse(&prim.blending).map_err(|e| e.to_string())?;
            if !prim.view_space && needs_uv {
                let spec_max = [
                    prim.spec.width.unwrap_or(0.0),
                    prim.spec.height.unwrap_or(0.0),
                    prim.spec.depth.unwrap_or(0.0),
                    prim.spec.radius.unwrap_or(0.0) * 2.0,
                ]
                .into_iter()
                .fold(1.0_f32, f32::max);
                let scale_max = prim.scale.iter().map(|v| v.abs()).fold(0.0_f32, f32::max);
                let excluded = prim.albedo_map.as_deref().is_some_and(|p| {
                    let lower = p.to_ascii_lowercase();
                    lower.contains("crate") || lower.contains("target") || lower.contains("decal")
                });
                if spec_max * scale_max >= 2.2 && !excluded {
                    triplanar_eligible.push(batches.len());
                }
            }
            batches.push(
                InstancedLitBatch::admit(key, vec![item])
                    .map_err(|e| e.to_string())?
                    .with_material(prim.transparent, blending, maps)
                    .with_view_space(prim.view_space),
            );
        }

        for inst in &proc_scene.instanced {
            let spec = spec_from_observed(&inst.spec)?;
            let model = cached_primitive(&mut primitive_cache, &spec)?;
            let maps = project_material_maps_cached(
                &mut texture_cache,
                project_root,
                inst.albedo_map.as_deref(),
                inst.normal_map.as_deref(),
                inst.roughness_map.as_deref(),
                inst.metallic_map.as_deref(),
                inst.emissive_map.as_deref(),
            )?;
            let needs_uv = !maps.is_empty();
            let mesh_name = if needs_uv {
                format!("{}#uv", model.meshes[0].name)
            } else {
                model.meshes[0].name.clone()
            };
            let key = (model.source_sha256.clone(), mesh_name);
            models.entry(key.clone()).or_insert_with(|| (Arc::clone(&model), 0, needs_uv));
            if inst.pickable {
                picks.push(PickBatch { batch: batches.len(), name: inst.name.clone(), instanced: true });
            }

            let mut items = Vec::with_capacity(inst.count);
            for (m_cols, c) in inst.transforms.iter().zip(inst.colors.iter()) {
                let mat = Mat4::from_cols_array(m_cols);
                items.push(
                    InstancedLitItem::admit(
                        mat,
                        [c[0], c[1], c[2], inst.opacity],
                        inst.metallic,
                        inst.roughness,
                        inst.emissive,
                    )
                    .and_then(|it| it.with_normal_scale(inst.normal_scale))
                    .map_err(|e| e.to_string())?,
                );
            }
            if record_physics {
                physics_visuals.insert(inst.name.clone(), VisualRow::instanced(batches.len(), items.iter().map(|item| item.model).collect()));
            }
            let blending = BlendMode::parse(&inst.blending).map_err(|e| e.to_string())?;
            batches.push(
                InstancedLitBatch::admit(key, items)
                    .map_err(|e| e.to_string())?
                    .with_material(inst.transparent, blending, maps),
            );
        }
    }

    if assets.iter().map(|row| row.path.as_str()).collect::<BTreeSet<_>>().len() > MAX_SCENE_ASSETS {
        return Err("interaction-camera.model3d: mounted asset count exceeds budget".into());
    }
    let mut loaded = BTreeMap::<String, (Arc<SceneAsset>, Arc<ModelData>, Arc<Vec<MaterialMaps>>)>::new();
    let mut retained = [0usize; 3];
    let mut admitted = BTreeSet::new();
    for row in assets {
        let root = project_root.ok_or("interaction-camera.model3d: missing project root")?;
        let (asset, model, asset_maps) = match loaded.entry(row.path.clone()) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                let (asset, model, asset_maps) = if let Some(loaded) = previous.and_then(|scene| scene.scene_assets.get(&row.path)) {
                    loaded.clone()
                } else {
                    let asset = Arc::new(SceneAsset::load(root, &row.path)?);
                    let model = Arc::new(asset.model.clone());
                    let asset_maps = Arc::new(extract_model_maps(&model)?);
                    (asset, model, asset_maps)
                };
                if admitted.insert(asset.identity.closure_sha256.clone()) {
                    for (total, bytes) in retained.iter_mut().zip(asset.retained_bytes) {
                        *total += bytes;
                    }
                    if retained[0] > MAX_SCENE_RAW * 2
                        || retained[1] > MAX_SCENE_GEOMETRY
                        || retained[2] > MAX_SCENE_GEOMETRY
                    {
                        return Err("interaction-camera.model3d: mounted asset closure exceeds budget".into());
                    }
                }
                entry.insert((asset, model, asset_maps))
            }
        };
        let row_transform = Mat4::from_scale_rotation_translation(
            Vec3::from_array(row.scale),
            Quat::from_euler(EulerRot::YXZ, row.yaw, row.pitch, 0.0),
            Vec3::from_array(row.position),
        );
        let (parts, target) = if let Some(name) = &row.instance {
            let parts = asset.select(name, [0.0; 3])?.collect::<Vec<_>>();
            let selected = asset.nodes.iter().find(|node| node.label.as_deref() == Some(name.as_str()));
            let target = selected.map_or(Vec3::ZERO, |node| node.world.transform_point3(Vec3::ZERO));
            (parts, target)
        } else {
            let parts = asset.nodes.iter().flat_map(|node| {
                node.primitives.iter().map(|&index| (index, node.world))
            }).collect::<Vec<_>>();
            (parts, Vec3::ZERO)
        };
        positions.insert(row.name.as_str(), row_transform.transform_point3(target));
        if record_physics {
            let meshes = parts.iter().enumerate().map(|(offset, (_, local))| (batches.len() + offset, *local)).collect();
            physics_visuals.insert(row.name.clone(), VisualRow::single(row_transform, meshes));
        }
        for (index, local) in parts {
            let transform = row_transform * local;
            let mesh = &model.meshes[index];
            let maps = asset_maps.get(index).cloned().unwrap_or_default();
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
            let key = (model.source_sha256.clone(), mesh_name);
            models.entry(key.clone()).or_insert_with(|| (Arc::clone(model), index, needs_uv));
            if row.pickable {
                picks.push(PickBatch { batch: batches.len(), name: row.name.clone(), instanced: false });
            }
            let mut item = InstancedLitItem::admit(
                transform,
                mesh.material.base_color,
                mesh.material.metallic,
                mesh.material.roughness.max(0.04),
                emissive_factor,
            ).map_err(|error| error.to_string())?;
            if (normal_scale - 1.0).abs() > 1e-6 {
                item = item.with_normal_scale(normal_scale).map_err(|error| error.to_string())?;
            }
            let mut batch = InstancedLitBatch::admit(key, vec![item]).map_err(|error| error.to_string())?;
            if needs_uv || is_blend || double_sided || alpha_mask {
                let blend = if is_blend { BlendMode::Normal } else { BlendMode::Opaque };
                batch = batch
                    .with_material(is_blend, blend, maps)
                    .with_double_sided(double_sided)
                    .with_alpha_mask(alpha_mask);
            }
            batches.push(batch);
        }
    }

    let far = observed
        .fog
        .as_ref()
        .map_or(200.0, |f| (f.far * 2.5).clamp(200.0, 1200.0));
    let projection = Projection::Perspective {
        fov_y_deg: observed.camera.as_ref().map_or(45.0, |cam| cam.fov),
        aspect: pixels[0].max(1.0) / pixels[1].max(1.0),
        near: 0.1,
        far,
    };
    let mut camera = Camera3d {
        eye: observed.camera.as_ref().map_or(default_eye, |cam| Vec3::from_array(cam.eye)),
        target: observed.camera.as_ref().map_or(Vec3::ZERO, |cam| Vec3::from_array(cam.target)),
        up: Vec3::Y,
        projection,
    };
    let mut camera_target = camera.target;
    let mut physics_camera_target = None;
    let controller = observed.controller.as_ref().map(|control| {
        let mut config = camera_config(control)?;
        if control.follow_heading && (config.mode != CameraMode::Follow || control.target_node.is_none()) {
            return Err("cameraController3d: follow_heading requires follow mode and target_node".into());
        }
        if let Some(name) = &control.target_node {
            config.target += positions.get(name.as_str()).ok_or_else(|| {
                format!("cameraController3d: target_node {name:?} has no projected position")
            })?;
            if let Some(origin) = physics_visuals.get(name).and_then(VisualRow::origin) {
                physics_camera_target = Some((name.clone(), config.target - origin, control.follow_heading));
            }
        }
        let mut controller = CameraController3d::new(config).map_err(|error| {
            format!("{} @{}..{}: {}: {error}", observed.module, control.span.start, control.span.end, control.name)
        })?;
        camera_target = config.target;
        camera = controller.step(CameraControlInput::default(), config.target, 0.0, projection)
            .map_err(|error| error.to_string())?;
        Ok::<_, String>(controller)
    }).transpose()?;
    let view_proj = if controller.is_some() || observed.camera.is_some() {
        camera.view_proj()
    } else {
        default_vp
    };

    let hemisphere = observed
        .hemisphere
        .as_ref()
        .map(|h| HemisphereLightDef::admit(h.sky_color, h.ground_color, h.energy))
        .transpose()
        .map_err(|e| e.to_string())?;

    let directionals = observed
        .directionals
        .iter()
        .map(|d| DirLightDef::admit(d.direction, d.color, d.energy))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let points = observed
        .points
        .iter()
        .map(|p| PointLightDef::admit(p.position, p.color, p.energy, p.distance, p.decay))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let spots = observed
        .spots
        .iter()
        .map(|s| {
            SpotLightDef::admit(
                s.position,
                s.target,
                s.color,
                s.energy,
                s.distance,
                s.decay,
                s.angle,
                s.penumbra,
            )
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let sky = observed
        .sky
        .as_ref()
        .map(|s| {
            SkyDef::admit(
                s.sun_direction,
                s.turbidity,
                s.rayleigh,
                s.mie_coefficient,
                s.mie_directional_g,
                s.exposure,
            )
        })
        .transpose()
        .map_err(|e| e.to_string())?;

    let env = observed
        .env
        .as_ref()
        .map(|e| {
            EnvLightDef::admit(
                &e.kind,
                e.intensity,
                e.sky_color,
                e.horizon_color,
                e.ground_color,
            )
        })
        .transpose()
        .map_err(|e| e.to_string())?;

    let fog = observed
        .fog
        .as_ref()
        .map(|f| {
            FogDef::admit(
                &f.mode,
                f.color,
                f.near,
                f.far,
                f.density,
                f.height_min,
                f.height_max,
            )
        })
        .transpose()
        .map_err(|e| e.to_string())?;

    let postfx = observed
        .postfx
        .as_ref()
        .map(|p| {
            PostFxDef::admit(
                &p.tonemapping,
                p.exposure,
                p.bloom_enabled,
                p.bloom_threshold,
                p.bloom_strength,
                p.bloom_radius,
            )
        })
        .transpose()
        .map_err(|e| e.to_string())?;

    let frame = LightingEnvFrame::admit(
        camera.eye,
        Some(view_proj),
        hemisphere,
        directionals,
        points,
        spots,
        sky,
        env,
        fog,
        batches,
    )
    .map_err(|e| e.to_string())?
    .with_postfx(postfx);

    let mut projected = ProjectedLightingEnv {
        models,
        frame,
        view_proj,
        camera,
        controller,
        camera_target,
        time_varying,
        picks,
        scene_assets: loaded,
        primitive_cache,
        texture_cache,
        physics_visuals,
        physics_camera_target,
        physics_camera_attached: false,
        physics_camera_heading: None,
        view_space,
        deform_visuals: BTreeMap::new(),
        triplanar_eligible,
        effect_projection,
        effect_batch_start: None,
        decal_batch_start: None,
        large_scene_batch_start: None,
        advanced_sim_batch_start: None,
    };
    projected.place_view_space();
    Ok(projected)
}

struct DecalAssets {
    plane: Arc<ModelData>,
    bullet_maps: MaterialMaps,
    scorch_maps: MaterialMaps,
}

fn decal_assets() -> &'static DecalAssets {
    static ASSETS: std::sync::OnceLock<DecalAssets> = std::sync::OnceLock::new();
    ASSETS.get_or_init(|| {
        let plane = Arc::new(
            generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Plane {
                width: 1.0,
                height: 1.0,
                width_segments: 1,
                height_segments: 1,
            }))
            .expect("unit plane decal mesh"),
        );

        let size = 64u32;
        let mut bullet_rgba = Vec::with_capacity((size * size * 4) as usize);
        let mut bullet_nrm = Vec::with_capacity((size * size * 4) as usize);
        let mut scorch_rgba = Vec::with_capacity((size * size * 4) as usize);

        for y in 0..size {
            let fy = (y as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            for x in 0..size {
                let fx = (x as f32 + 0.5) / size as f32 * 2.0 - 1.0;
                let r = (fx * fx + fy * fy).sqrt();
                let ang = fy.atan2(fx);
                let crack = (ang * 7.0).sin() * 0.14 + (ang * 13.0 + 1.1).cos() * 0.08;

                // Bullet hole: dark core + ragged chip ring + dust falloff
                let hole_r = r + crack * 0.25;
                let core = 1.0 - ((hole_r - 0.16) / 0.14).clamp(0.0, 1.0);
                let rim = ((hole_r - 0.18) / 0.12).clamp(0.0, 1.0)
                    * (1.0 - ((hole_r - 0.34) / 0.32).clamp(0.0, 1.0));
                let b_alpha = (core * 0.96 + rim * 0.52).clamp(0.0, 1.0);
                let b_shade = (30.0 * (1.0 - core) + 64.0 * rim).clamp(16.0, 110.0) as u8;
                bullet_rgba.extend_from_slice(&[
                    b_shade,
                    b_shade.saturating_sub(3),
                    b_shade.saturating_sub(6),
                    (b_alpha * 255.0).round() as u8,
                ]);

                // Pitted radial normal for crisp catchlight on the impact rim
                let n_push = if r < 0.42 && r > 1e-4 {
                    (0.42 - r) * 1.4
                } else {
                    0.0
                };
                let nvec = Vec3::new(-fx * n_push, -fy * n_push, 1.0).normalize_or(Vec3::Z);
                bullet_nrm.extend_from_slice(&[
                    ((nvec.x * 0.5 + 0.5) * 255.0).round() as u8,
                    ((nvec.y * 0.5 + 0.5) * 255.0).round() as u8,
                    ((nvec.z * 0.5 + 0.5) * 255.0).round() as u8,
                    255,
                ]);

                // Grenade scorch mark: radial soot rays
                let flame = (ang * 9.0 + 0.4).sin() * 0.16 + (ang * 5.0 - 0.7).cos() * 0.12;
                let s_r = (r + flame * (r * 0.45)).max(0.0);
                let soot = (1.0 - (s_r / 0.92).clamp(0.0, 1.0)).powf(1.55);
                let s_col = (24.0 + 28.0 * s_r).clamp(20.0, 72.0) as u8;
                scorch_rgba.extend_from_slice(&[
                    s_col,
                    s_col.saturating_sub(3),
                    s_col.saturating_sub(6),
                    (soot * 225.0).round() as u8,
                ]);
            }
        }

        let bullet_albedo = MaterialImage::admit(size, size, bullet_rgba, true).expect("bullet decal albedo");
        let bullet_normal = MaterialImage::admit(size, size, bullet_nrm, false).expect("bullet decal normal");
        let scorch_albedo = MaterialImage::admit(size, size, scorch_rgba, true).expect("scorch decal albedo");

        DecalAssets {
            plane,
            bullet_maps: MaterialMaps {
                albedo: Some(bullet_albedo),
                normal: Some(bullet_normal),
                ..MaterialMaps::default()
            },
            scorch_maps: MaterialMaps {
                albedo: Some(scorch_albedo),
                ..MaterialMaps::default()
            },
        }
    })
}

fn publish(
    runtime: &mut SurfaceRuntime,
    surface: SurfaceId,
    candidate: &ProjectedLightingEnv,
    entities: &mut Option<entities::EntityLayer>,
    poses: &entities::PoseState,
    elapsed: f32,
) -> Result<u64, String> {
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            let mut next_store = scene.store.staged();
            let before_rewrites = next_store.uploads.snapshot().buffer_rewrites;
            let mut active_shas = BTreeSet::new();
            for ((sha, _), (model, index, needs_uv)) in &candidate.models {
                active_shas.insert(sha.as_str());
                if *needs_uv {
                    next_store
                        .get_or_upload_scene_with_uv(gpu, model, *index)
                        .map_err(|error| error.to_string())?;
                } else {
                    next_store
                        .get_or_upload_scene(gpu, model, *index)
                        .map_err(|error| error.to_string())?;
                }
            }
            let after_rewrites = next_store.uploads.snapshot().buffer_rewrites;
            if let Some(layer) = entities {
                let frame = layer.compose(candidate, poses, elapsed)?;
                layer.keep_meshes(&mut active_shas);
                next_store.retain_models(|sha| active_shas.contains(sha));
                scene.mesh.set_lighting_env_frame(gpu, Some(frame.clone()))
                    .map_err(|error| error.to_string())?;
                layer.presented = frame;
            } else {
                next_store.retain_models(|sha| active_shas.contains(sha));
                scene.mesh.set_lighting_env_frame(gpu, Some(candidate.frame.clone()))
                    .map_err(|error| error.to_string())?;
            }
            scene.view_proj = candidate.view_proj;
            scene.store = next_store;
            Ok::<_, String>((after_rewrites.saturating_sub(before_rewrites) / 2) as u64)
        })
        .ok_or("lighting-env.surface: missing 3D surface")?
}

#[cfg(test)]
mod tests {
    use super::{load_material_image, project_material_maps_cached};
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn runtime_material_loader_rejects_escape_and_missing_root() {
        let root = Path::new(".");
        for bad in ["", "../escape.png", "/abs/path.png", "\\\\unc\\a.png", "C:drive.png"] {
            let err = load_material_image(Some(root), bad, true).unwrap_err();
            assert!(
                err.contains("materials-postfx.path-escape"),
                "expected materials-postfx.path-escape for '{bad}', got: {err}"
            );
        }
        let no_root = load_material_image(None, "textures/albedo.png", true).unwrap_err();
        assert!(no_root.contains("materials-postfx.no-root"), "got: {no_root}");
    }

    #[test]
    fn material_map_cache_reuses_decoded_image_and_checks_escapes() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("age_tex_cache_test_{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        let tex_path = dir.join("albedo.png");
        let png_1x1: &[u8] = &[
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 184, 227,
            160, 240, 31, 0, 5, 116, 2, 60, 217, 181, 235, 244, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66,
            96, 130,
        ];
        std::fs::write(&tex_path, png_1x1).unwrap();

        let mut cache = BTreeMap::new();
        let first = project_material_maps_cached(&mut cache, Some(&dir), Some("albedo.png"), None, None, None, None)
            .unwrap();
        assert!(first.albedo.is_some());
        assert_eq!(cache.len(), 1);

        // Remove disk file to prove the second call hits the in-memory cache without disk I/O.
        std::fs::remove_file(&tex_path).unwrap();
        let second = project_material_maps_cached(&mut cache, Some(&dir), Some("albedo.png"), None, None, None, None)
            .unwrap();
        assert_eq!(first.albedo, second.albedo);

        let esc = project_material_maps_cached(&mut cache, Some(&dir), Some("../albedo.png"), None, None, None, None)
            .unwrap_err();
        assert!(esc.contains("materials-postfx.path-escape"), "{esc}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
