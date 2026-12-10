//! Mount checked `primitive3d` and `instancedMesh` (`age3d.procedural-instancing.v1`)
//! scenes through the shared 3D surface runtime and GPU instancing pipeline.

use std::collections::{BTreeMap, BTreeSet};
#[cfg(windows)]
use std::path::Path;
#[cfg(windows)]
use std::rc::Rc;

#[cfg(windows)]
use ace_av::age_package::project_procedural_instancing;
use ace_av::age_package::{
    observe_procedural_instancing, ExecLimits, ObservedPrimitiveSpec, ObservedProceduralScene,
};
use ace_core::source::age_component::ScenarioOp;
use ace_core::source::age_package::AgePackageCompilation;
use agp::assets::ModelData;
use agp::core::composition::{SurfaceId, ViewId};
use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::instancing::{InstancedBatch, InstancedFrame, InstancedItem};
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

pub const DEFAULT_AMBIENT: [f32; 3] = [0.22, 0.24, 0.28];
pub const DEFAULT_SKY: [f32; 4] = [0.025, 0.032, 0.048, 1.0];

#[derive(Clone)]
struct ProjectedProcedural {
    models: BTreeMap<(String, String), ModelData>,
    frame: InstancedFrame,
}

/// CPU-validated procedural scene candidate awaiting atomic publication onto a
/// live `ProceduralSceneSession`. Dropping it leaves GPU state untouched.
pub struct ProceduralSceneCandidate {
    owner: u64,
    generation: u64,
    modules: Vec<(String, String)>,
    entry: String,
    compiled: AgePackageCompilation,
    projected: ProjectedProcedural,
}

pub struct PreparedProceduralScene {
    session: AgeSession,
    #[cfg(windows)]
    ac: Option<AcAssetGuest>,
    #[cfg(windows)]
    a2r: Option<A2rAssetGuest>,
    current: ProjectedProcedural,
}

pub struct ProceduralSceneSession {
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
    pixels: [f32; 2],
    mesh_uploads: u64,
    current: ProjectedProcedural,
}

impl PreparedProceduralScene {
    #[cfg(windows)]
    pub fn load_ac(
        modules: &[(String, String)],
        entry: &str,
        module_directory: &Path,
    ) -> Result<Self, String> {
        let module = AcAssetModule::load_with_profile(
            modules.to_vec(),
            entry,
            module_directory,
            AssetProfile::Instancing,
        )
        .map_err(|error| error.to_string())?;
        Self::from_ac(module)
    }

    #[cfg(windows)]
    pub fn prepare_ac(
        modules: &[(String, String)],
        entry: &str,
        module_output: &Path,
    ) -> Result<Self, String> {
        let module = AcAssetModule::build_with_profile(
            modules.to_vec(),
            entry,
            module_output,
            AssetProfile::Instancing,
        )
        .map_err(|error| error.to_string())?;
        Self::from_ac(module)
    }

    #[cfg(windows)]
    fn from_ac(module: Rc<AcAssetModule>) -> Result<Self, String> {
        let session =
            AgeSession::open_procedural_instancing_modules(&module.sources, &module.entry)
                .map_err(join)?;
        let guest = AcAssetGuest::open(module, Path::new("."), &session.compiled().description)
            .map_err(|error| error.to_string())?;
        let current = project_ac(session.compiled(), &guest.state(), None)?;
        Ok(Self {
            session,
            ac: Some(guest),
            a2r: None,
            current,
        })
    }

    #[cfg(windows)]
    pub fn load_a2r(
        modules: &[(String, String)],
        entry: &str,
        module_directory: &Path,
    ) -> Result<Self, String> {
        let module = A2rAssetModule::load(
            modules.to_vec(),
            entry,
            module_directory,
            AssetProfile::Instancing,
        )?;
        Self::from_a2r(module)
    }

    #[cfg(windows)]
    pub fn prepare_a2r(
        modules: &[(String, String)],
        entry: &str,
        module_output: &Path,
    ) -> Result<Self, String> {
        let module = A2rAssetModule::build(
            modules.to_vec(),
            entry,
            module_output,
            AssetProfile::Instancing,
        )?;
        Self::from_a2r(module)
    }

    #[cfg(windows)]
    fn from_a2r(module: Rc<A2rAssetModule>) -> Result<Self, String> {
        let session =
            AgeSession::open_procedural_instancing_modules(&module.sources, &module.entry)
                .map_err(join)?;
        let guest = A2rAssetGuest::open(module, Path::new("."))?;
        let current = project_a2r(session.compiled(), &guest, None)?;
        Ok(Self {
            session,
            ac: None,
            a2r: Some(guest),
            current,
        })
    }

    pub fn mount(
        self,
        runtime: &mut SurfaceRuntime,
        pixels: [f32; 2],
        view_proj: Mat4,
    ) -> Result<ProceduralSceneSession, String> {
        let Self {
            session,
            #[cfg(windows)]
            ac,
            #[cfg(windows)]
            a2r,
            current,
        } = self;
        let gpu = runtime.gpu();
        let device = gpu.token().ordinal;

        let mut store = MeshStore::default();
        let before_rewrites = store.uploads.snapshot().buffer_rewrites;
        for model in current.models.values() {
            store
                .get_or_upload_scene(gpu, model, 0)
                .map_err(|error| error.to_string())?;
        }
        let after_rewrites = store.uploads.snapshot().buffer_rewrites;
        let mesh_uploads = (after_rewrites.saturating_sub(before_rewrites) / 2) as u64;

        let mut mesh = MeshPipeline::new_scene(gpu, OffscreenTarget::FORMAT)
            .map_err(|error| error.to_string())?;
        mesh.set_instanced_frame(gpu, Some((current.frame.clone(), DEFAULT_AMBIENT)))
            .map_err(|error| error.to_string())?;

        let content = Scene3dContent {
            screen_overlay: None,
            text_overlay: None,
            hud_overlay: None,
            mesh,
            store,
            instances: Vec::new(),
            sky: DEFAULT_SKY,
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
                    .map_err(|e| e.to_string())?;
                return Err(error.to_string());
            }
        };

        Ok(ProceduralSceneSession {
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
            pixels,
            mesh_uploads,
            current,
        })
    }
}

impl ProceduralSceneSession {
    pub fn mount(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        pixels: [f32; 2],
        view_proj: Mat4,
    ) -> Result<Self, String> {
        let session =
            AgeSession::open_procedural_instancing_modules(modules, entry).map_err(join)?;
        let current = project(session.compiled(), None)?;
        PreparedProceduralScene {
            session,
            #[cfg(windows)]
            ac: None,
            #[cfg(windows)]
            a2r: None,
            current,
        }
        .mount(runtime, pixels, view_proj)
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

    pub fn stats(&self, runtime: &SurfaceRuntime) -> Option<Render3dStats> {
        runtime.last_scene_stats(self.surface)
    }

    pub fn send(&mut self, runtime: &mut SurfaceRuntime, message: &str) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        let elapsed = self.elapsed;
        let time_override = (elapsed > 0.0).then_some(elapsed);
        #[cfg(windows)]
        if let Some(guest) = &mut self.ac {
            let compiled = self.session.compiled();
            let candidate = guest
                .send(message, |state| {
                    project_ac(compiled, &state, time_override).map_err(ac_error)
                })
                .map_err(|error| error.to_string())?;
            let uploads = publish(runtime, self.surface, &candidate)?;
            self.current = candidate;
            self.mesh_uploads += uploads;
            self.generation = next;
            return Ok(());
        }
        #[cfg(windows)]
        if let Some(guest) = &self.a2r {
            let compiled = self.session.compiled();
            let mut candidate_guest = guest.reopen(Path::new("."))?;
            replay_a2r_messages(&mut candidate_guest, &self.a2r_messages)?;
            candidate_guest
                .dispatch_message(message)
                .map_err(|error| error.to_string())?;
            let candidate = project_a2r(compiled, &candidate_guest, time_override)?;
            let uploads = publish(runtime, self.surface, &candidate)?;
            self.a2r = Some(candidate_guest);
            self.a2r_messages.push(message.to_owned());
            self.current = candidate;
            self.mesh_uploads += uploads;
            self.generation = next;
            return Ok(());
        }
        let (_, (projected, uploads)) = self
            .session
            .schedule_checked(
                vec![ScenarioOp::Send {
                    instance: 0,
                    msg: message.into(),
                }],
                |compiled| {
                    let candidate = project(compiled, time_override).map_err(|e| vec![e])?;
                    let uploads = publish(runtime, self.surface, &candidate).map_err(|e| vec![e])?;
                    Ok((candidate, uploads))
                },
            )
            .map_err(join)?;
        self.current = projected;
        self.mesh_uploads += uploads;
        self.generation = next;
        Ok(())
    }

    pub fn advance(&mut self, runtime: &mut SurfaceRuntime, seconds: f32) -> Result<(), String> {
        self.tick(runtime, seconds)
    }

    pub fn step(&mut self, runtime: &mut SurfaceRuntime, seconds: f32) -> Result<(), String> {
        self.tick(runtime, seconds)
    }

    /// Resize the offscreen procedural surface and update default perspective aspect.
    pub fn resize(&mut self, runtime: &mut SurfaceRuntime, pixels: [f32; 2]) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        if !pixels.iter().all(|v| v.is_finite() && *v >= 1.0) {
            return Err("invalid: procedural scene resize dimensions must be finite and >= 1.0".into());
        }
        if self.pixels == pixels {
            return Ok(());
        }
        runtime
            .resize_surface(self.surface, pixels)
            .map_err(|error| error.to_string())?;
        let aspect = pixels[0] / pixels[1];
        let next_vp = Camera3d {
            eye: Vec3::new(0.0, 4.0, 10.0),
            target: Vec3::ZERO,
            up: Vec3::Y,
            projection: Projection::Perspective {
                fov_y_deg: 45.0,
                aspect,
                near: 0.1,
                far: 200.0,
            },
        }
        .view_proj();
        runtime
            .with_scene3d_mut(self.surface, |scene, _| {
                scene.view_proj = next_vp;
            })
            .ok_or("procedural-scene.surface: missing 3D surface")?;
        self.pixels = pixels;
        self.generation = next;
        Ok(())
    }

    /// Reset simulation clock (`t = 0.0`) on the mounted procedural surface.
    pub fn reset_elapsed(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        let candidate = self.project_for(None)?;
        let uploads = publish(runtime, self.surface, &candidate)?;
        self.current = candidate;
        self.elapsed = 0.0;
        self.mesh_uploads += uploads;
        self.generation = next;
        Ok(())
    }

    fn project_for(&self, time_override: Option<f32>) -> Result<ProjectedProcedural, String> {
        #[cfg(windows)]
        if let Some(guest) = &self.ac {
            return project_ac(self.session.compiled(), &guest.state(), time_override);
        } else if let Some(guest) = &self.a2r {
            return project_a2r(self.session.compiled(), guest, time_override);
        }
        project(self.session.compiled(), time_override)
    }

    fn tick(&mut self, runtime: &mut SurfaceRuntime, seconds: f32) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        if !seconds.is_finite() || seconds < 0.0 {
            return Err("invalid: procedural scene tick seconds must be finite and non-negative".into());
        }
        if seconds == 0.0 {
            return Ok(());
        }
        let next_elapsed = self.elapsed + seconds;
        if !next_elapsed.is_finite() {
            return Err("invalid: procedural scene elapsed time overflow".into());
        }
        let candidate = self.project_for(Some(next_elapsed))?;
        let uploads = publish(runtime, self.surface, &candidate)?;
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
    ) -> Result<ProceduralSceneCandidate, String> {
        if self.session.is_stopped() {
            return Err("procedural-scene.stopped: this scene is closed".into());
        }
        #[cfg(windows)]
        if self.ac.is_some() || self.a2r.is_some() {
            return Err("procedural-scene.native: stage_update requires AV session".into());
        }
        let compiled = self.session.stage_modules(modules, entry).map_err(join)?;
        let time_override = (self.elapsed > 0.0).then_some(self.elapsed);
        let projected = project(&compiled, time_override)?;
        Ok(ProceduralSceneCandidate {
            owner: self.session.pid(),
            generation: self.generation,
            modules: modules.to_vec(),
            entry: entry.to_owned(),
            compiled,
            projected,
        })
    }

    pub fn publish_update(
        &mut self,
        runtime: &mut SurfaceRuntime,
        candidate: ProceduralSceneCandidate,
    ) -> Result<(), String> {
        if candidate.owner != self.session.pid() || candidate.generation != self.generation {
            return Err("procedural-scene.stale-candidate: owner or generation changed".into());
        }
        let next = self.next_generation(runtime)?;
        let uploads = publish(runtime, self.surface, &candidate.projected)?;
        self.session
            .commit_modules(candidate.modules, candidate.entry, candidate.compiled)
            .map_err(join)?;
        self.current = candidate.projected;
        self.mesh_uploads += uploads;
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
            self.a2r = None;
            self.a2r_messages.clear();
        }
        self.current.models.clear();
        self.current.frame.batches.clear();
        self.current.frame.total_instances = 0;
        Ok(())
    }

    fn next_generation(&self, runtime: &SurfaceRuntime) -> Result<u64, String> {
        self.check_device(runtime)?;
        if self.session.is_stopped() {
            return Err("procedural-scene.stopped: this scene is closed".into());
        }
        self.generation
            .checked_add(1)
            .ok_or_else(|| "procedural-scene.generation: exhausted".into())
    }

    fn check_device(&self, runtime: &SurfaceRuntime) -> Result<(), String> {
        if runtime.gpu().token().ordinal != self.device {
            return Err("procedural-scene.device: scene belongs to another device epoch".into());
        }
        Ok(())
    }
}

fn join(errors: Vec<String>) -> String {
    errors.join("\n")
}

#[cfg(windows)]
fn ac_error(detail: String) -> agp::render2d::tilemap::MapError {
    agp::render2d::tilemap::MapError::new("procedural-scene.ac", detail)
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
) -> Result<ProjectedProcedural, String> {
    let observed = project_procedural_instancing(
        &compiled.description,
        0,
        time_override,
        |row, attr, axis| state.scene_value(row, attr, axis),
        |row, attr, count, t, width| state.batch_values(row, attr, count, t, width),
    )?
    .ok_or("procedural-scene.component: expected at least one primitive3d or instancedMesh row")?;
    build_projected(observed)
}

#[cfg(windows)]
fn project_a2r(
    compiled: &AgePackageCompilation,
    guest: &A2rAssetGuest,
    time_override: Option<f32>,
) -> Result<ProjectedProcedural, String> {
    let observed = project_procedural_instancing(
        &compiled.description,
        0,
        time_override,
        |row, attr, axis| guest.scene_value(row, attr, axis),
        |row, attr, count, t, width| guest.batch_values(row, attr, count, t, width),
    )?
    .ok_or("procedural-scene.component: expected at least one primitive3d or instancedMesh row")?;
    build_projected(observed)
}

fn project(
    compiled: &AgePackageCompilation,
    time_override: Option<f32>,
) -> Result<ProjectedProcedural, String> {
    let observed: ObservedProceduralScene =
        observe_procedural_instancing(compiled, 0, 0, time_override, &ExecLimits::default())?
            .ok_or("procedural-scene.component: expected at least one primitive3d or instancedMesh row")?;
    build_projected(observed)
}

fn build_projected(observed: ObservedProceduralScene) -> Result<ProjectedProcedural, String> {

    let mut models = BTreeMap::new();
    let mut batches = Vec::new();

    for prim in &observed.primitives {
        let spec = spec_from_observed(&prim.spec)?;
        let model = generate_primitive(&spec).map_err(|e| e.to_string())?;
        let key = (model.source_sha256.clone(), model.meshes[0].name.clone());
        models.entry(key.clone()).or_insert(model);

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
        let item = InstancedItem::admit(
            matrix,
            [prim.color[0], prim.color[1], prim.color[2], 1.0],
        )
        .map_err(|e| e.to_string())?;
        batches.push(InstancedBatch::admit(key, vec![item]).map_err(|e| e.to_string())?);
    }

    for inst in &observed.instanced {
        let spec = spec_from_observed(&inst.spec)?;
        let model = generate_primitive(&spec).map_err(|e| e.to_string())?;
        let key = (model.source_sha256.clone(), model.meshes[0].name.clone());
        models.entry(key.clone()).or_insert(model);

        let mut items = Vec::with_capacity(inst.count);
        for (m_cols, c) in inst.transforms.iter().zip(inst.colors.iter()) {
            let mat = Mat4::from_cols_array(m_cols);
            items.push(
                InstancedItem::admit(mat, [c[0], c[1], c[2], 1.0]).map_err(|e| e.to_string())?,
            );
        }
        batches.push(InstancedBatch::admit(key, items).map_err(|e| e.to_string())?);
    }

    if batches.is_empty() {
        return Err("procedural-scene.component: no batches projected".into());
    }
    let frame = InstancedFrame::admit(batches).map_err(|e| e.to_string())?;
    Ok(ProjectedProcedural { models, frame })
}

fn publish(
    runtime: &mut SurfaceRuntime,
    surface: SurfaceId,
    candidate: &ProjectedProcedural,
) -> Result<u64, String> {
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            let mut next_store = scene.store.staged();
            let before_rewrites = next_store.uploads.snapshot().buffer_rewrites;
            let mut active_shas = BTreeSet::new();
            for ((sha, _), model) in &candidate.models {
                active_shas.insert(sha.as_str());
                next_store
                    .get_or_upload_scene(gpu, model, 0)
                    .map_err(|error| error.to_string())?;
            }
            let after_rewrites = next_store.uploads.snapshot().buffer_rewrites;
            next_store.retain_models(|sha| active_shas.contains(sha));
            scene
                .mesh
                .set_instanced_frame(gpu, Some((candidate.frame.clone(), DEFAULT_AMBIENT)))
                .map_err(|error| error.to_string())?;
            scene.store = next_store;
            Ok::<_, String>((after_rewrites.saturating_sub(before_rewrites) / 2) as u64)
        })
        .ok_or("procedural-scene.surface: missing 3D surface")?
}

fn opt_seg(v: Option<i32>, default: u32) -> Result<u32, String> {
    match v {
        Some(n) => u32::try_from(n).map_err(|_| "invalid procedural geometry: segment count must be positive".into()),
        None => Ok(default),
    }
}

pub(crate) fn spec_from_observed(obs: &ObservedPrimitiveSpec) -> Result<PrimitiveSpec, String> {
    let kind = match obs.kind.as_str() {
        "box" => PrimitiveKind::Box {
            width: obs.width.unwrap_or(1.0),
            height: obs.height.unwrap_or(1.0),
            depth: obs.depth.unwrap_or(1.0),
        },
        "sphere" => PrimitiveKind::Sphere {
            radius: obs.radius.unwrap_or(0.5),
            width_segments: opt_seg(obs.width_segments.or(obs.segments), 24)?,
            height_segments: opt_seg(obs.height_segments.or(obs.segments), 16)?,
        },
        "cylinder" => {
            let default_r = obs.radius.unwrap_or(0.5);
            PrimitiveKind::Cylinder {
                radius_top: obs.radius_top.unwrap_or(default_r),
                radius_bottom: obs.radius_bottom.unwrap_or(default_r),
                height: obs.height.unwrap_or(1.0),
                radial_segments: opt_seg(obs.radial_segments.or(obs.segments), 24)?,
            }
        }
        "cone" => PrimitiveKind::Cone {
            radius: obs.radius.unwrap_or(0.5),
            height: obs.height.unwrap_or(1.0),
            radial_segments: opt_seg(obs.radial_segments.or(obs.segments), 24)?,
        },
        "capsule" => PrimitiveKind::Capsule {
            radius: obs.radius.unwrap_or(0.25),
            length: obs.height.unwrap_or(0.5),
            cap_segments: opt_seg(obs.cap_segments, 8)?,
            radial_segments: opt_seg(obs.radial_segments.or(obs.segments), 24)?,
        },
        "plane" => PrimitiveKind::Plane {
            width: obs.width.unwrap_or(1.0),
            height: obs.depth.or(obs.height).unwrap_or(1.0),
            width_segments: opt_seg(obs.width_segments.or(obs.segments), 1)?,
            height_segments: opt_seg(obs.height_segments.or(obs.segments), 1)?,
        },
        "torus" => PrimitiveKind::Torus {
            radius: obs.radius.unwrap_or(0.5),
            tube: obs.tube.unwrap_or(0.2),
            radial_segments: opt_seg(obs.radial_segments.or(obs.segments), 16)?,
            tubular_segments: opt_seg(obs.tubular_segments.or(obs.segments), 24)?,
        },
        other => {
            return Err(format!("invalid procedural geometry: unknown primitive kind `{other}`"));
        }
    };
    let mut spec = PrimitiveSpec::new(kind);
    spec.double_sided = obs.double_sided;
    Ok(spec)
}
