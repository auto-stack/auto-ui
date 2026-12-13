//! Mount checked AGE assets through the shared 3D surface runtime.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::rc::Rc;
use std::sync::Arc;

use ace_av::age_package::{
    observe_opaque_pbr, observe_scene_asset_rows, observe_transform_clips, ExecLimits,
    ObservedOpaquePbr, ObservedSceneAssetRow, ObservedTransformClip,
};
#[cfg(windows)]
use ace_av::age_package::{project_opaque_pbr, project_scene_asset_rows, project_transform_clips};
use ace_core::source::age_component::ScenarioOp;
use ace_core::source::age_package::{
    AgePackageCompilation, AgePbrMaterialBinding, AgeSceneElement, AgeViewExit,
};
use agp::core::composition::{SurfaceId, ViewId};
use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::pbr::{DirectionalLight, DirectionalSet, OpaquePbrFrame, PbrMaterial};
use agp::render3d::pipeline::{MeshInstance, MeshPipeline, MeshStore, StagedOpaquePbr};
use agp::renderer::{device::GpuDevice, target::OffscreenTarget};
use glam::{Mat4, Vec3};

use crate::age_session::AgeSession;
#[cfg(windows)]
use crate::a2r_asset::{A2rAssetGuest, A2rAssetModule};
#[cfg(windows)]
use crate::ac_asset::{AcAssetGuest, AcAssetModule, AssetProfile, CandidateState};
use crate::authoring::assets::{MAX_GEOMETRY, MAX_RAW_TOTAL, MAX_SCENE_ASSETS};
use crate::authoring::gfx_host_arms::NeutralGfxHost;
use crate::authoring::scene_assets::{SceneAsset, SceneIdentity};

mod playback;
use playback::ScenePlayback;

#[derive(Clone)]
struct SceneDraw {
    asset: Arc<SceneAsset>,
    primitive: usize,
    world: Mat4,
}

#[derive(Clone)]
struct ProjectedScene {
    draws: Vec<SceneDraw>,
    pbr: Option<OpaquePbrFrame>,
    animations: BTreeMap<String, ScenePlayback>,
}

/// An unpublished CPU candidate can be dropped without affecting the current
/// scene. It may only be published by the session and generation that made it.
pub struct SceneAssetCandidate {
    owner: u64,
    generation: u64,
    scene: ProjectedScene,
    #[cfg(windows)]
    ac: Option<AcAssetGuest>,
    #[cfg(windows)]
    a2r: Option<A2rAssetGuest>,
}

pub struct SceneAssetSession {
    session: AgeSession,
    #[cfg(windows)]
    ac: Option<AcAssetGuest>,
    #[cfg(windows)]
    ac_messages: Vec<String>,
    #[cfg(windows)]
    a2r: Option<A2rAssetGuest>,
    #[cfg(windows)]
    a2r_messages: Vec<String>,
    asset_root: PathBuf,
    surface: SurfaceId,
    view: ViewId,
    generation: u64,
    device: u64,
    current: ProjectedScene,
}

/// Checked source and resource closure awaiting a 3D surface.
pub struct PreparedSceneAsset {
    session: AgeSession,
    #[cfg(windows)]
    ac: Option<AcAssetGuest>,
    #[cfg(windows)]
    a2r: Option<A2rAssetGuest>,
    asset_root: PathBuf,
    current: ProjectedScene,
}

#[cfg(windows)]
#[derive(Clone, Copy)]
pub enum SceneAssetProfile {
    Static,
    Pbr,
    Clips,
}

impl SceneAssetSession {
    pub fn mount(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        pixels: [f32; 2],
        view_proj: Mat4,
    ) -> Result<Self, String> {
        let session = AgeSession::open_scene_asset_modules(modules, entry).map_err(join)?;
        Self::mount_session(runtime, session, asset_root, pixels, view_proj)
    }

    pub fn mount_pbr(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        pixels: [f32; 2],
        view_proj: Mat4,
    ) -> Result<Self, String> {
        let session = AgeSession::open_opaque_pbr_scene_modules(modules, entry).map_err(join)?;
        Self::mount_session(runtime, session, asset_root, pixels, view_proj)
    }

    pub fn mount_animated(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        pixels: [f32; 2],
        view_proj: Mat4,
    ) -> Result<Self, String> {
        let session = AgeSession::open_transform_clip_modules(modules, entry).map_err(join)?;
        Self::mount_session(runtime, session, asset_root, pixels, view_proj)
    }

    fn mount_session(
        runtime: &mut SurfaceRuntime,
        session: AgeSession,
        asset_root: &Path,
        pixels: [f32; 2],
        view_proj: Mat4,
    ) -> Result<Self, String> {
        let current = project(session.compiled(), asset_root, &BTreeMap::new())?;
        PreparedSceneAsset {
            session,
            #[cfg(windows)]
            ac: None,
            #[cfg(windows)]
            a2r: None,
            asset_root: asset_root.to_owned(),
            current,
        }
        .mount(runtime, pixels, view_proj)
    }
}

impl PreparedSceneAsset {
    #[cfg(windows)]
    pub fn load_ac(
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        module_directory: &Path,
        profile: SceneAssetProfile,
    ) -> Result<Self, String> {
        let profile = match profile {
            SceneAssetProfile::Static => AssetProfile::Scene,
            SceneAssetProfile::Pbr => AssetProfile::Pbr,
            SceneAssetProfile::Clips => AssetProfile::Clips,
        };
        let module = AcAssetModule::load_with_profile(
            modules.to_vec(), entry, module_directory, profile,
        ).map_err(|error| error.to_string())?;
        Self::from_ac(module, asset_root, &[], &BTreeMap::new())
    }

    /// Prepare the static source and make the resource requests from AC.
    #[cfg(windows)]
    pub fn prepare_ac(
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        module_output: &Path,
    ) -> Result<Self, String> {
        Self::prepare_ac_profile(modules, entry, asset_root, module_output, AssetProfile::Scene)
    }

    #[cfg(windows)]
    pub fn prepare_ac_pbr(
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        module_output: &Path,
    ) -> Result<Self, String> {
        Self::prepare_ac_profile(modules, entry, asset_root, module_output, AssetProfile::Pbr)
    }

    #[cfg(windows)]
    pub fn prepare_ac_animated(
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        module_output: &Path,
    ) -> Result<Self, String> {
        Self::prepare_ac_profile(modules, entry, asset_root, module_output, AssetProfile::Clips)
    }

    #[cfg(windows)]
    fn prepare_ac_profile(
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        module_output: &Path,
        profile: AssetProfile,
    ) -> Result<Self, String> {
        let module = AcAssetModule::build_with_profile(
            modules.to_vec(),
            entry,
            module_output,
            profile,
        )
        .map_err(|error| error.to_string())?;
        Self::from_ac(module, asset_root, &[], &BTreeMap::new())
    }

    #[cfg(windows)]
    fn from_ac(
        module: Rc<AcAssetModule>,
        asset_root: &Path,
        messages: &[String],
        previous: &BTreeMap<String, ScenePlayback>,
    ) -> Result<Self, String> {
        let open: fn(&[(String, String)], &str) -> Result<AgeSession, Vec<String>> = match module.profile {
            AssetProfile::Scene => AgeSession::open_scene_asset_modules,
            AssetProfile::Pbr => AgeSession::open_opaque_pbr_scene_modules,
            AssetProfile::Clips => AgeSession::open_transform_clip_modules,
            AssetProfile::Map
            | AssetProfile::Topdown
            | AssetProfile::Model
            | AssetProfile::Material
            | AssetProfile::Editor
            | AssetProfile::Instancing
            | AssetProfile::LightingEnv
            | AssetProfile::PostFx
            | AssetProfile::Wave2
            | AssetProfile::Wave3 => {
                return Err("scene-asset.ac.profile: expected a scene asset module".into());
            }
        };
        let session = open(&module.sources, &module.entry).map_err(join)?;
        let mut guest = AcAssetGuest::open(module, asset_root, &session.compiled().description)
            .map_err(|error| error.to_string())?;
        replay_scene_messages(&mut guest, messages)?;
        let current = project_ac(session.compiled(), &guest.state(), previous)?;
        Ok(Self {
            session,
            ac: Some(guest),
            a2r: None,
            asset_root: asset_root.to_owned(),
            current,
        })
    }

    #[cfg(windows)]
    pub fn load_a2r(
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        module_directory: &Path,
        profile: SceneAssetProfile,
    ) -> Result<Self, String> {
        let profile = match profile {
            SceneAssetProfile::Static => AssetProfile::Scene,
            SceneAssetProfile::Pbr => AssetProfile::Pbr,
            SceneAssetProfile::Clips => AssetProfile::Clips,
        };
        let module = A2rAssetModule::load(modules.to_vec(), entry, module_directory, profile)?;
        Self::from_a2r(module, asset_root, &[], &BTreeMap::new())
    }

    #[cfg(windows)]
    pub fn prepare_a2r(
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        module_output: &Path,
    ) -> Result<Self, String> {
        Self::prepare_a2r_profile(modules, entry, asset_root, module_output, AssetProfile::Scene)
    }

    #[cfg(windows)]
    pub fn prepare_a2r_pbr(
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        module_output: &Path,
    ) -> Result<Self, String> {
        Self::prepare_a2r_profile(modules, entry, asset_root, module_output, AssetProfile::Pbr)
    }

    #[cfg(windows)]
    pub fn prepare_a2r_animated(
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        module_output: &Path,
    ) -> Result<Self, String> {
        Self::prepare_a2r_profile(modules, entry, asset_root, module_output, AssetProfile::Clips)
    }

    #[cfg(windows)]
    fn prepare_a2r_profile(
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        module_output: &Path,
        profile: AssetProfile,
    ) -> Result<Self, String> {
        let module = A2rAssetModule::build(modules.to_vec(), entry, module_output, profile)?;
        Self::from_a2r(module, asset_root, &[], &BTreeMap::new())
    }

    #[cfg(windows)]
    fn from_a2r(
        module: Rc<A2rAssetModule>,
        asset_root: &Path,
        messages: &[String],
        previous: &BTreeMap<String, ScenePlayback>,
    ) -> Result<Self, String> {
        let open: fn(&[(String, String)], &str) -> Result<AgeSession, Vec<String>> =
            match module.profile {
                AssetProfile::Scene => AgeSession::open_scene_asset_modules,
                AssetProfile::Pbr => AgeSession::open_opaque_pbr_scene_modules,
                AssetProfile::Clips => AgeSession::open_transform_clip_modules,
                AssetProfile::Map
                | AssetProfile::Topdown
                | AssetProfile::Model
                | AssetProfile::Material
                | AssetProfile::Editor
                | AssetProfile::Instancing
                | AssetProfile::LightingEnv
                | AssetProfile::PostFx
                | AssetProfile::Wave2
                | AssetProfile::Wave3 => {
                    return Err("scene-asset.a2r.profile: expected a scene asset module".into());
                }
            };
        let session = open(&module.sources, &module.entry).map_err(join)?;
        let mut guest = A2rAssetGuest::open(module, asset_root)?;
        replay_a2r_messages(&mut guest, messages)?;
        let current = project_a2r(session.compiled(), &guest, previous)?;
        Ok(Self {
            session,
            ac: None,
            a2r: Some(guest),
            asset_root: asset_root.to_owned(),
            current,
        })
    }

    pub fn mount(
        self,
        runtime: &mut SurfaceRuntime,
        pixels: [f32; 2],
        view_proj: Mat4,
    ) -> Result<SceneAssetSession, String> {
        let Self {
            session,
            #[cfg(windows)]
            ac,
            #[cfg(windows)]
            a2r,
            asset_root,
            current,
        } = self;
        if current.draws.is_empty() {
            return Err("scene-asset.component: mount needs at least one scene asset row".into());
        }
        let gpu = runtime.gpu();
        let device = gpu.token().ordinal;
        let (store, instances) = stage(gpu, &MeshStore::default(), &current.draws)?;
        let mut mesh = MeshPipeline::new_scene(gpu, OffscreenTarget::FORMAT)
            .map_err(|error| error.to_string())?;
        mesh.set_opaque_pbr(gpu, current.pbr.clone(), instances.len())
            .map_err(|error| error.to_string())?;
        let content = Scene3dContent {
            screen_overlay: None,
            text_overlay: None,
            hud_overlay: None,
            mesh,
            store,
            instances,
            sky: [0.015, 0.018, 0.028, 1.0],
            view_proj,
        };
        let surface = runtime
            .add_surface(pixels, SurfaceContent::Scene3d(Box::new(content)))
            .map_err(|error| error.to_string())?;
        let view = match runtime.add_view(surface, true) {
            Ok(view) => view,
            Err(error) => {
                runtime
                    .drop_surface(surface)
                    .map_err(|error| error.to_string())?;
                return Err(error.to_string());
            }
        };
        Ok(SceneAssetSession {
            session,
            #[cfg(windows)]
            ac,
            #[cfg(windows)]
            ac_messages: Vec::new(),
            #[cfg(windows)]
            a2r,
            #[cfg(windows)]
            a2r_messages: Vec::new(),
            asset_root,
            surface,
            view,
            generation: 0,
            device,
            current,
        })
    }
}

impl SceneAssetSession {
    pub fn surface(&self) -> SurfaceId {
        self.surface
    }

    pub fn view(&self) -> ViewId {
        self.view
    }

    pub fn generation(&self) -> u64 {
        self.generation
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

    pub fn identities(&self) -> impl Iterator<Item = &SceneIdentity> {
        let mut seen = BTreeSet::new();
        self.current.draws.iter().filter_map(move |draw| {
            let identity = &draw.asset.identity;
            seen.insert(&identity.closure_sha256).then_some(identity)
        })
    }

    pub fn prepare_reload(&self) -> Result<SceneAssetCandidate, String> {
        if self.session.is_stopped() {
            return Err("scene-asset.stopped: this scene is closed".into());
        }
        #[cfg(windows)]
        if let Some(accepted) = &self.ac {
            let mut guest = accepted
                .reopen(&self.asset_root, &self.session.compiled().description)
                .map_err(|error| error.to_string())?;
            replay_scene_messages(&mut guest, &self.ac_messages)?;
            let scene = project_ac(self.session.compiled(), &guest.state(), &self.current.animations)?;
            return Ok(SceneAssetCandidate {
                owner: self.session.pid(),
                generation: self.generation,
                scene,
                ac: Some(guest),
                a2r: None,
            });
        }
        #[cfg(windows)]
        if let Some(accepted) = &self.a2r {
            let mut guest = accepted.reopen(&self.asset_root)?;
            replay_a2r_messages(&mut guest, &self.a2r_messages)?;
            let scene = project_a2r(self.session.compiled(), &guest, &self.current.animations)?;
            return Ok(SceneAssetCandidate {
                owner: self.session.pid(),
                generation: self.generation,
                scene,
                ac: None,
                a2r: Some(guest),
            });
        }
        Ok(SceneAssetCandidate {
            owner: self.session.pid(),
            generation: self.generation,
            scene: project(self.session.compiled(), &self.asset_root, &self.current.animations)?,
            #[cfg(windows)]
            ac: None,
            #[cfg(windows)]
            a2r: None,
        })
    }

    pub fn publish_reload(
        &mut self,
        runtime: &mut SurfaceRuntime,
        candidate: SceneAssetCandidate,
    ) -> Result<(), String> {
        if candidate.owner != self.session.pid() || candidate.generation != self.generation {
            return Err("scene-asset.stale-candidate: owner or generation changed".into());
        }
        let next = self.next_generation(runtime)?;
        self.current = publish(runtime, self.surface, candidate.scene)?;
        #[cfg(windows)]
        {
            self.ac = candidate.ac;
            self.a2r = candidate.a2r;
        }
        self.generation = next;
        Ok(())
    }

    pub fn update_module(
        &mut self,
        runtime: &mut SurfaceRuntime,
        module: &str,
        source: &str,
    ) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        #[cfg(windows)]
        if let Some(accepted) = &self.ac {
            let module = accepted
                .replace_module(module, source)
                .map_err(|error| error.to_string())?;
            let prepared = PreparedSceneAsset::from_ac(
                module, &self.asset_root, &self.ac_messages, &self.current.animations,
            )?;
            self.current = publish(runtime, self.surface, prepared.current)?;
            self.session = prepared.session;
            self.ac = prepared.ac;
            self.generation = next;
            return Ok(());
        }
        #[cfg(windows)]
        if let Some(accepted) = &self.a2r {
            let module = accepted
                .replace_module(module, source)
                .map_err(|error| error.to_string())?;
            let prepared = PreparedSceneAsset::from_a2r(
                module,
                &self.asset_root,
                &self.a2r_messages,
                &self.current.animations,
            )?;
            self.current = publish(runtime, self.surface, prepared.current)?;
            self.session = prepared.session;
            self.a2r = prepared.a2r;
            self.generation = next;
            return Ok(());
        }
        let (_, scene) = self
            .session
            .update_module_checked(module, source, |compiled| {
                let candidate = project(compiled, &self.asset_root, &self.current.animations)
                    .map_err(|error| vec![error])?;
                publish(runtime, self.surface, candidate).map_err(|error| vec![error])
            })
            .map_err(join)?;
        self.current = scene;
        self.generation = next;
        Ok(())
    }

    /// Execute an authored event and admit the resulting scene before
    /// publishing the event history or modifying the current surface.
    pub fn send(&mut self, runtime: &mut SurfaceRuntime, message: &str) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        #[cfg(windows)]
        if let Some(guest) = &mut self.ac {
            let compiled = self.session.compiled();
            let previous = &self.current.animations;
            // Authored events re-admit the resource closure. Keep the live
            // root when the identity matches. A different closure comes
            // with a newly initialized root and the accepted message history.
            let mut refreshed = guest.reopen(&self.asset_root, &compiled.description)
                .map_err(|error| error.to_string())?;
            let changed = !guest.same_scene_assets(&refreshed);
            let target = if changed {
                replay_scene_messages(&mut refreshed, &self.ac_messages)?;
                &mut refreshed
            } else {
                guest
            };
            self.current = runtime.with_scene3d_mut(self.surface, |scene, gpu| {
                let staged = target.send(message, move |state| {
                    let candidate = project_ac(compiled, &state, previous).map_err(scene_error)?;
                    stage_scene(scene, gpu, candidate).map_err(scene_error)
                }).map_err(|error| error.to_string())?;
                Ok::<_, String>(staged.publish())
            })
            .ok_or("scene-asset.surface: missing current 3D projection")??;
            if changed {
                self.ac = Some(refreshed);
            }
            self.ac_messages.push(message.to_owned());
            self.generation = next;
            return Ok(());
        }
        #[cfg(windows)]
        if let Some(guest) = &self.a2r {
            let compiled = self.session.compiled();
            let previous = &self.current.animations;
            // Reopen a fresh A2R DLL copy so asset closures are re-admitted
            // and a rejected event leaves the live instance completely untouched.
            let mut candidate_guest = guest.reopen(&self.asset_root)?;
            replay_a2r_messages(&mut candidate_guest, &self.a2r_messages)?;
            candidate_guest
                .dispatch_message(message)
                .map_err(|error| error.to_string())?;
            let candidate = project_a2r(compiled, &candidate_guest, previous)?;
            self.current = runtime
                .with_scene3d_mut(self.surface, |scene, gpu| {
                    let staged = stage_scene(scene, gpu, candidate)?;
                    Ok::<_, String>(staged.publish())
                })
                .ok_or("scene-asset.surface: missing current 3D projection")??;
            self.a2r = Some(candidate_guest);
            self.a2r_messages.push(message.to_owned());
            self.generation = next;
            return Ok(());
        }
        let (_, scene) = self
            .session
            .schedule_checked(
                vec![ScenarioOp::Send {
                    instance: 0,
                    msg: message.into(),
                }],
                |compiled| {
                    let candidate = project(compiled, &self.asset_root, &self.current.animations)
                        .map_err(|error| vec![error])?;
                    publish(runtime, self.surface, candidate).map_err(|error| vec![error])
                },
            )
            .map_err(join)?;
        self.current = scene;
        self.generation = next;
        Ok(())
    }

    /// Advance this world's animations once. Drawing or adding a view does
    /// not advance the clock and never reopens source or assets.
    pub fn advance(&mut self, runtime: &mut SurfaceRuntime, elapsed: f32) -> Result<(), String> {
        self.tick(runtime, elapsed, false)
    }

    pub fn step(&mut self, runtime: &mut SurfaceRuntime, elapsed: f32) -> Result<(), String> {
        self.tick(runtime, elapsed, true)
    }

    fn tick(&mut self, runtime: &mut SurfaceRuntime, elapsed: f32, step: bool) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        if !elapsed.is_finite() || elapsed < 0.0 {
            return Err("invalid: node animation world tick".into());
        }
        if elapsed == 0.0 || self.current.animations.is_empty() {
            return Ok(());
        }
        let mut candidate = self.current.clone();
        for animation in candidate.animations.values_mut() {
            animation.tick(elapsed, step, &mut candidate.draws)?;
        }
        if let Some(pbr) = &mut candidate.pbr {
            if pbr.has_shadow_caster() {
                pbr.update_shadow_bounds(shadow_bounds(&candidate.draws)?)
                    .map_err(|error| error.to_string())?;
            }
        }
        self.current = publish(runtime, self.surface, candidate)?;
        self.generation = next;
        Ok(())
    }

    pub fn close(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
        self.check_device(runtime)?;
        self.session.stop_checked(|| {
            runtime
                .drop_viewed_surface(self.view)
                .map_err(|error| error.to_string())
        })?;
        #[cfg(windows)]
        {
            self.ac = None;
            self.ac_messages.clear();
            self.a2r = None;
            self.a2r_messages.clear();
        }
        self.current.draws.clear();
        self.current.animations.clear();
        self.current.pbr = None;
        Ok(())
    }

    fn next_generation(&self, runtime: &SurfaceRuntime) -> Result<u64, String> {
        self.check_device(runtime)?;
        if self.session.is_stopped() {
            return Err("scene-asset.stopped: this scene is closed".into());
        }
        self.generation
            .checked_add(1)
            .ok_or_else(|| "scene-asset.generation: exhausted".into())
    }

    fn check_device(&self, runtime: &SurfaceRuntime) -> Result<(), String> {
        if runtime.gpu().token().ordinal != self.device {
            return Err("scene-asset.device: scene belongs to another device epoch".into());
        }
        Ok(())
    }
}

fn join(errors: Vec<String>) -> String {
    errors.join("\n")
}

fn project(
    compiled: &AgePackageCompilation,
    asset_root: &Path,
    previous: &BTreeMap<String, ScenePlayback>,
) -> Result<ProjectedScene, String> {
    let host = NeutralGfxHost::new(Vec::new(), asset_root);
    project_with(
        compiled,
        previous,
        |index| {
            Ok(SceneRows {
                assets: observe_scene_asset_rows(compiled, index)?,
                clips: observe_transform_clips(compiled, index, 0, &ExecLimits::default())?,
                pbr: observe_opaque_pbr(compiled, index, 0, &ExecLimits::default())?,
            })
        },
        |path, animated| {
            let asset = if animated {
                host.animated_scene_asset(path)
            } else {
                host.scene_asset(path)
            };
            asset.map(Arc::new)
        },
    )
}

#[cfg(windows)]
fn project_ac(
    compiled: &AgePackageCompilation,
    state: &CandidateState<'_>,
    previous: &BTreeMap<String, ScenePlayback>,
) -> Result<ProjectedScene, String> {
    let description = &compiled.description;
    project_with(
        compiled,
        previous,
        |index| {
            Ok(SceneRows {
                assets: project_scene_asset_rows(description, index)?,
                clips: project_transform_clips(description, index, |row, attr, axis| {
                    state.scene_value(row, attr, axis)
                })?,
                pbr: project_opaque_pbr(description, index, |row, attr, axis| {
                    state.scene_value(row, attr, axis)
                })?,
            })
        },
        |path, animated| state.scene_files(path, animated),
    )
}

#[cfg(windows)]
fn scene_error(detail: String) -> agp::render2d::tilemap::MapError {
    agp::render2d::tilemap::MapError::new("scene-asset.ac", detail)
}

#[cfg(windows)]
fn replay_scene_messages(guest: &mut AcAssetGuest, messages: &[String]) -> Result<(), String> {
    for message in messages {
        guest.send(message, |_| Ok(())).map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(windows)]
fn project_a2r(
    compiled: &AgePackageCompilation,
    guest: &A2rAssetGuest,
    previous: &BTreeMap<String, ScenePlayback>,
) -> Result<ProjectedScene, String> {
    let description = &compiled.description;
    project_with(
        compiled,
        previous,
        |index| {
            Ok(SceneRows {
                assets: project_scene_asset_rows(description, index)?,
                clips: project_transform_clips(description, index, |row, attr, axis| {
                    guest.scene_value(row, attr, axis)
                })?,
                pbr: project_opaque_pbr(description, index, |row, attr, axis| {
                    guest.scene_value(row, attr, axis)
                })?,
            })
        },
        |path, animated| guest.scene_files(path, animated),
    )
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

struct SceneRows {
    assets: Vec<ObservedSceneAssetRow>,
    clips: BTreeMap<String, ObservedTransformClip>,
    pbr: Option<ObservedOpaquePbr>,
}

fn project_with(
    compiled: &AgePackageCompilation,
    previous: &BTreeMap<String, ScenePlayback>,
    read_rows: impl FnOnce(usize) -> Result<SceneRows, String>,
    mut load: impl FnMut(&str, bool) -> Result<Arc<SceneAsset>, String>,
) -> Result<ProjectedScene, String> {
    let mut roots = compiled
        .description
        .components
        .iter()
        .enumerate()
        .filter(|(_, component)| {
            component.module == compiled.description.entry
                && component.exits.contains(&AgeViewExit::View3d)
        });
    let (index, root) = roots
        .next()
        .ok_or("scene-asset.component: entry needs a scene asset node")?;
    if roots.next().is_some() {
        return Err("scene-asset.component: entry must select one scene asset node".into());
    }
    if root.scene.iter().any(|row| {
        !matches!(
            row.element,
            AgeSceneElement::SceneAsset(_)
                | AgeSceneElement::PbrMaterial
                | AgeSceneElement::PbrDirectionalLight
                | AgeSceneElement::PbrDirectionalSet
        )
    }) {
        return Err("unsupported: this scene asset surface requires static asset rows".into());
    }
    let SceneRows { assets: rows, clips, pbr } = read_rows(index)?;
    let mut materials = BTreeMap::new();
    let mut lights = Vec::new();
    if let Some(pbr) = &pbr {
        for (name, m) in &pbr.materials {
            let material = PbrMaterial::admit(
                m.base_color_linear,
                m.metallic,
                m.roughness,
                m.emissive,
                m.alpha,
            )
            .map_err(|error| {
                format!(
                    "{} @{}..{}: {name}: {error}",
                    pbr.module, m.span.start, m.span.end
                )
            })?;
            materials.insert(name.as_str(), material);
        }
        for light in &pbr.lights {
            lights.push(
                DirectionalLight::admit(light.direction, light.color, light.energy).map_err(
                    |error| {
                        format!(
                            "{} @{}..{}: {error}",
                            pbr.module, light.span.start, light.span.end
                        )
                    },
                )?,
            );
        }
    }
    let mut draws = Vec::new();
    let mut draw_materials = Vec::new();
    let mut admitted = BTreeSet::new();
    let mut retained = [0; 3];
    let mut assets = BTreeMap::<(&str, bool), Arc<SceneAsset>>::new();
    let mut animations = BTreeMap::new();
    for row in &rows {
        let controls = clips.get(&row.name);
        let asset_key = (row.path.as_str(), controls.is_some());
        let asset = if let Some(existing) = assets.get(&asset_key) {
            Arc::clone(existing)
        } else {
            if assets.len() >= MAX_SCENE_ASSETS {
                return Err("resource limit: mounted scene asset count".into());
            }
            let imported = load(&row.path, controls.is_some()).map_err(|error| {
                format!(
                    "{} @{}..{}: {error}",
                    row.asset_module, row.path_span.start, row.path_span.end
                )
            })?;
            assets.insert(asset_key, Arc::clone(&imported));
            imported
        };
        if admitted.insert(asset.identity.closure_sha256.clone()) {
            for (total, bytes) in retained.iter_mut().zip(asset.retained_bytes) {
                *total += bytes;
            }
            if retained[0] > MAX_RAW_TOTAL
                || retained[1] > MAX_GEOMETRY
                || retained[2] > MAX_GEOMETRY
            {
                return Err("resource limit: mounted scene closure union".into());
            }
        }
        let selection_error = |error| {
            format!(
                "{} @{}..{}: {error}",
                root.module, row.instance_span.start, row.instance_span.end
            )
        };
        let first = draws.len();
        if let Some(controls) = controls {
            let mut playback = ScenePlayback::prepare(
                &asset, &row.instance, row.position, controls, previous.get(&row.name),
            ).map_err(|error| format!("{} @{}..{}: {error}", root.module, controls.span.start, controls.span.end))?;
            retained[1] += playback.pose_bytes();
            if retained[1] > MAX_GEOMETRY {
                return Err("resource limit: mounted scene animation pose union".into());
            }
            playback.add_targets(&mut draws).map_err(selection_error)?;
            animations.insert(row.name.clone(), playback);
        } else {
            let parts = asset.select(&row.instance, row.position).map_err(selection_error)?;
            draws.extend(parts.map(|(primitive, world)| SceneDraw { asset: Arc::clone(&asset), primitive, world }));
        }
        if draws.len() > agp::render3d::pipeline::MAX_INSTANCES {
            return Err("resource limit: scene draw instances".into());
        }
        for draw in &draws[first..] {
            if pbr.is_some() {
                let material = match &row.pbr_material {
                    Some(AgePbrMaterialBinding::Imported) => {
                        let values = &asset.model.meshes[draw.primitive].material;
                        let [r, g, b, alpha] = values.base_color;
                        PbrMaterial::admit(
                            [r, g, b],
                            values.metallic,
                            values.roughness,
                            [0.0; 3],
                            alpha,
                        )
                        .map_err(|error| {
                            format!(
                                "{} @{}..{}: imported material {}: {error}",
                                root.module,
                                row.instance_span.start,
                                row.instance_span.end,
                                values.name,
                            )
                        })?
                    }
                    Some(AgePbrMaterialBinding::Named(name)) => {
                        *materials.get(name.as_str()).ok_or_else(|| {
                            format!(
                                "{}: missing checked PBR material for {}",
                                root.module, row.name
                            )
                        })?
                    }
                    None => {
                        return Err(format!(
                            "{}: missing checked PBR binding for {}",
                            root.module, row.name
                        ))
                    }
                };
                draw_materials.push(material);
            }
        }
    }
    let frame = if let Some(pbr) = pbr {
        let wrap = |error| {
            format!(
                "{} @{}..{}: {error}",
                pbr.module, pbr.span.start, pbr.span.end
            )
        };
        let caster = pbr
            .shadow_caster
            .map(usize::try_from)
            .transpose()
            .map_err(|_| {
                wrap("unsupported PBR: shadow caster index must be nonnegative".to_owned())
            })?;
        let bounds = if caster.is_some() {
            shadow_bounds(&draws).map_err(|error| wrap(error.to_owned()))?
        } else {
            (Vec3::ZERO, 1.0)
        };
        let lighting = DirectionalSet::admit(lights, caster, pbr.ambient, pbr.eye, bounds)
            .map_err(|error| wrap(error.to_string()))?;
        Some(
            OpaquePbrFrame::admit(lighting, draw_materials)
                .map_err(|error| wrap(error.to_string()))?,
        )
    } else {
        None
    };
    Ok(ProjectedScene { draws, pbr: frame, animations })
}

fn shadow_bounds(draws: &[SceneDraw]) -> Result<(Vec3, f32), &'static str> {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for draw in draws {
        for &position in &draw.asset.model.meshes[draw.primitive].positions {
            let position = draw.world.transform_point3(Vec3::from_array(position));
            if !position.is_finite() {
                return Err("invalid PBR: non-finite world shadow bounds");
            }
            min = min.min(position);
            max = max.max(position);
        }
    }
    let center = min * 0.5 + max * 0.5;
    let radius = (max * 0.5 - min * 0.5).length();
    Ok((center, (radius * 1.01).max(0.01)))
}

fn stage(
    gpu: &GpuDevice,
    current: &MeshStore,
    draws: &[SceneDraw],
) -> Result<(MeshStore, Vec<MeshInstance>), String> {
    let mut store = current.staged();
    let mut identities = BTreeSet::new();
    let mut instances = Vec::with_capacity(draws.len());
    for draw in draws {
        let model = &draw.asset.model;
        identities.insert(model.source_sha256.as_str());
        let (name, _) = store
            .get_or_upload_scene(gpu, model, draw.primitive)
            .map_err(|error| error.to_string())?;
        instances.push(MeshInstance {
            mesh: (model.source_sha256.clone(), name),
            model: draw.world,
        });
    }
    store.retain_models(|sha| identities.contains(sha));
    Ok((store, instances))
}

fn publish(
    runtime: &mut SurfaceRuntime,
    surface: SurfaceId,
    candidate: ProjectedScene,
) -> Result<ProjectedScene, String> {
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            Ok(stage_scene(scene, gpu, candidate)?.publish())
        })
        .ok_or("scene-asset.surface: missing current 3D projection")?
}

struct StagedScene<'a> {
    pbr: StagedOpaquePbr<'a>,
    store: &'a mut MeshStore,
    instances: &'a mut Vec<MeshInstance>,
    next_store: MeshStore,
    next_instances: Vec<MeshInstance>,
    projection: ProjectedScene,
}

impl StagedScene<'_> {
    fn publish(self) -> ProjectedScene {
        self.pbr.publish();
        *self.store = self.next_store;
        *self.instances = self.next_instances;
        self.projection
    }
}

fn stage_scene<'a>(
    scene: &'a mut Scene3dContent,
    gpu: &GpuDevice,
    projection: ProjectedScene,
) -> Result<StagedScene<'a>, String> {
    let (next_store, next_instances) = stage(gpu, &scene.store, &projection.draws)?;
    let pbr = scene.mesh.stage_opaque_pbr(gpu, projection.pbr.clone(), next_instances.len())
        .map_err(|error| error.to_string())?;
    Ok(StagedScene {
        pbr,
        store: &mut scene.store,
        instances: &mut scene.instances,
        next_store,
        next_instances,
        projection,
    })
}
