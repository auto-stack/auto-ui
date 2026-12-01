//! Mount the checked static AGE scene through the shared 3D surface runtime.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ace_av::age_package::observe_scene_asset_rows;
use ace_core::source::age_package::{AgePackageCompilation, AgeSceneElement, AgeViewExit};
use agp::core::composition::{SurfaceId, ViewId};
use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::pipeline::{MeshInstance, MeshPipeline, MeshStore};
use agp::renderer::{device::GpuDevice, target::OffscreenTarget};
use glam::Mat4;

use crate::age_session::AgeSession;
use crate::authoring::assets::{MAX_ASSETS, MAX_GEOMETRY, MAX_RAW_TOTAL};
use crate::authoring::gfx_host_arms::NeutralGfxHost;
use crate::authoring::scene_assets::{SceneAsset, SceneIdentity};

struct SceneDraw {
    asset: Arc<SceneAsset>,
    primitive: usize,
    world: Mat4,
}

/// An unpublished CPU candidate can be dropped without affecting the current
/// scene. It may only be published by the session and generation that made it.
pub struct SceneAssetCandidate {
    owner: u64,
    generation: u64,
    draws: Vec<SceneDraw>,
}

pub struct SceneAssetSession {
    session: AgeSession,
    asset_root: PathBuf,
    surface: SurfaceId,
    view: ViewId,
    generation: u64,
    device: u64,
    current: Vec<SceneDraw>,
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
        let current = project(session.compiled(), asset_root)?;
        if current.is_empty() {
            return Err("scene-asset.component: mount needs at least one scene asset row".into());
        }
        let gpu = runtime.gpu();
        let device = gpu.token().ordinal;
        let (store, instances) = stage(gpu, &MeshStore::default(), &current)?;
        let content = Scene3dContent {
            screen_overlay: None,
            text_overlay: None,
            hud_overlay: None,
            mesh: MeshPipeline::new_scene(gpu, OffscreenTarget::FORMAT)
                .map_err(|error| error.to_string())?,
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
        Ok(Self {
            session,
            asset_root: asset_root.to_owned(),
            surface,
            view,
            generation: 0,
            device,
            current,
        })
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

    pub fn identities(&self) -> impl Iterator<Item = &SceneIdentity> {
        let mut seen = BTreeSet::new();
        self.current.iter().filter_map(move |draw| {
            let identity = &draw.asset.identity;
            seen.insert(&identity.closure_sha256).then_some(identity)
        })
    }

    pub fn prepare_reload(&self) -> Result<SceneAssetCandidate, String> {
        if self.session.is_stopped() {
            return Err("scene-asset.stopped: this scene is closed".into());
        }
        Ok(SceneAssetCandidate {
            owner: self.session.pid(),
            generation: self.generation,
            draws: project(self.session.compiled(), &self.asset_root)?,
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
        publish(runtime, self.surface, &candidate.draws)?;
        self.current = candidate.draws;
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
        let (_, draws) = self
            .session
            .update_module_checked(module, source, |compiled| {
                let draws = project(compiled, &self.asset_root).map_err(|error| vec![error])?;
                publish(runtime, self.surface, &draws).map_err(|error| vec![error])?;
                Ok(draws)
            })
            .map_err(join)?;
        self.current = draws;
        self.generation = next;
        Ok(())
    }

    pub fn close(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
        self.check_device(runtime)?;
        runtime
            .drop_viewed_surface(self.view)
            .map_err(|error| error.to_string())?;
        self.session.stop()?;
        self.current.clear();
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

fn project(compiled: &AgePackageCompilation, asset_root: &Path) -> Result<Vec<SceneDraw>, String> {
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
    if root
        .scene
        .iter()
        .any(|row| !matches!(row.element, AgeSceneElement::SceneAsset(_)))
    {
        return Err("unsupported: this scene asset surface requires static asset rows".into());
    }
    let rows = observe_scene_asset_rows(compiled, index)?;
    let host = NeutralGfxHost::new(Vec::new(), asset_root);
    let mut draws = Vec::new();
    let mut admitted = BTreeSet::new();
    let mut retained = [0; 3];
    let mut assets = BTreeMap::<&str, Arc<SceneAsset>>::new();
    for row in &rows {
        let asset = if let Some(existing) = assets.get(row.path.as_str()) {
            Arc::clone(existing)
        } else {
            if assets.len() >= MAX_ASSETS {
                return Err("resource limit: mounted scene asset count".into());
            }
            let imported = Arc::new(host.scene_asset(&row.path).map_err(|error| {
                format!(
                    "{} @{}..{}: {error}",
                    row.asset_module, row.path_span.start, row.path_span.end
                )
            })?);
            assets.insert(&row.path, Arc::clone(&imported));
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
        let parts = asset.select(&row.instance, row.position).map_err(|error| {
            format!(
                "{} @{}..{}: {error}",
                root.module, row.instance_span.start, row.instance_span.end
            )
        })?;
        for (primitive, world) in parts {
            if draws.len() == agp::render3d::pipeline::MAX_INSTANCES {
                return Err("resource limit: scene draw instances".into());
            }
            draws.push(SceneDraw {
                asset: Arc::clone(&asset),
                primitive,
                world,
            });
        }
    }
    Ok(draws)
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
    draws: &[SceneDraw],
) -> Result<(), String> {
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            let (store, instances) = stage(gpu, &scene.store, draws)?;
            scene.store = store;
            scene.instances = instances;
            Ok(())
        })
        .ok_or("scene-asset.surface: missing current 3D projection")?
}
