//! Mount checked `primitive3d` and `instancedMesh` (`age3d.procedural-instancing.v1`)
//! scenes through the shared 3D surface runtime and GPU instancing pipeline.

use std::collections::{BTreeMap, BTreeSet};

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
use agp::renderer::target::OffscreenTarget;
use glam::{EulerRot, Mat4, Quat, Vec3};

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

pub struct ProceduralSceneSession {
    session: AgeSession,
    surface: SurfaceId,
    view: ViewId,
    generation: u64,
    device: u64,
    elapsed: f32,
    mesh_uploads: u64,
    current: ProjectedProcedural,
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
        let projected = project(session.compiled(), None)?;
        let gpu = runtime.gpu();
        let device = gpu.token().ordinal;

        let mut store = MeshStore::default();
        let before_rewrites = store.uploads.snapshot().buffer_rewrites;
        for model in projected.models.values() {
            store
                .get_or_upload_scene(gpu, model, 0)
                .map_err(|error| error.to_string())?;
        }
        let after_rewrites = store.uploads.snapshot().buffer_rewrites;
        let mesh_uploads = (after_rewrites.saturating_sub(before_rewrites) / 2) as u64;

        let mut mesh = MeshPipeline::new_scene(gpu, OffscreenTarget::FORMAT)
            .map_err(|error| error.to_string())?;
        mesh.set_instanced_frame(gpu, Some((projected.frame.clone(), DEFAULT_AMBIENT)))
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

        Ok(Self {
            session,
            surface,
            view,
            generation: 0,
            device,
            elapsed: 0.0,
            mesh_uploads,
            current: projected,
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

    pub fn mesh_uploads(&self) -> u64 {
        self.mesh_uploads
    }

    pub fn elapsed(&self) -> f32 {
        self.elapsed
    }

    pub fn stats(&self, runtime: &SurfaceRuntime) -> Option<Render3dStats> {
        runtime.last_scene_stats(self.surface)
    }

    pub fn send(&mut self, runtime: &mut SurfaceRuntime, message: &str) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        let elapsed = self.elapsed;
        let time_override = (elapsed > 0.0).then_some(elapsed);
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
        let candidate = project(self.session.compiled(), Some(next_elapsed))?;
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

fn project(
    compiled: &AgePackageCompilation,
    time_override: Option<f32>,
) -> Result<ProjectedProcedural, String> {
    let observed: ObservedProceduralScene =
        observe_procedural_instancing(compiled, 0, 0, time_override, &ExecLimits::default())?
            .ok_or("procedural-scene.component: expected at least one primitive3d or instancedMesh row")?;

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
