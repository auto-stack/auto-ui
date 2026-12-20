//! Resident W3-4 state: 3D Gaussian Splatting (`splat3d`, GPU Radix Sort, and
//! shared-depth compositing alongside opaque scene meshes).

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use ace_av::age_package::{
    project_gaussian_splat, ExecLimits, InteractionEventSession, ObservedGaussianSplat,
    SplatCommand, SplatPreset as AvSplatPreset, SplatSortMode as AvSplatSortMode,
};
use ace_core::source::age_package::AgePackageCompilation;
use ace_core::source::age_resources::CAP_AGE3D_GAUSSIAN_SPLAT;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::{SplatPreset, SplatSortMode, SplatSpec};
use glam::{Mat4, Vec3};
use serde::Serialize;

use super::advanced_sim::AdvancedSimState;
use super::{
    join, project_interaction, publish, AgeSession, InteractionProfile, LightingEnvSession,
    PreparedLightingEnv, ProjectedLightingEnv,
};

type Dispatch<'a> = dyn FnOnce(&InteractionEventSession, &ExecLimits) -> Result<(), String> + 'a;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SplatWitness {
    pub preset: &'static str,
    pub count: u32,
    pub sort_mode: &'static str,
    pub depth_test: bool,
    pub splat_scale: f32,
    pub opacity_scale: f32,
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GaussianSplatWitness {
    pub profile: &'static str,
    pub elapsed: f32,
    pub splats: BTreeMap<String, SplatWitness>,
}

fn preset_label(p: SplatPreset) -> &'static str {
    match p {
        SplatPreset::Bonsai => "bonsai",
        SplatPreset::Garden => "garden",
        SplatPreset::Ring => "ring",
        SplatPreset::Sculpture => "sculpture",
    }
}

fn sort_label(s: SplatSortMode) -> &'static str {
    match s {
        SplatSortMode::GpuRadix => "gpu_radix",
        SplatSortMode::None => "none",
    }
}

fn parse_sort_mode(raw: &str) -> Result<SplatSortMode, String> {
    match raw {
        "gpu_radix" => Ok(SplatSortMode::GpuRadix),
        "none" => Ok(SplatSortMode::None),
        other => Err(format!(
            "splat3d: sort_mode must be `gpu_radix` or `none`, got `{other}`"
        )),
    }
}

fn resolve_splat_source(project_root: Option<&Path>, raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty() {
        return Err("gaussian-splat.path-escape: empty source path".to_owned());
    }
    let rel = Path::new(raw);
    if rel.is_absolute() {
        return Err(format!(
            "gaussian-splat.path-escape: `{raw}` must be relative to the project directory"
        ));
    }
    for comp in rel.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "gaussian-splat.path-escape: `{raw}` escapes the project directory"
                ));
            }
            Component::CurDir | Component::Normal(_) => {}
        }
    }
    let root = project_root
        .ok_or_else(|| "gaussian-splat.no-root: relative splat source requires a project root".to_owned())?;
    Ok(root.join(rel))
}

#[derive(Clone)]
pub(super) struct GaussianSplatState {
    specs: Vec<SplatSpec>,
    index_by_id: BTreeMap<String, usize>,
    advanced_sim: Option<AdvancedSimState>,
}

impl GaussianSplatState {
    pub(super) fn from_compiled(
        compiled: &AgePackageCompilation,
        component: usize,
        project_root: Option<&Path>,
    ) -> Result<Self, String> {
        Self::from_compiled_inner(compiled, component, project_root, true)
    }

    pub(super) fn from_compiled_flat(
        compiled: &AgePackageCompilation,
        component: usize,
        project_root: Option<&Path>,
    ) -> Result<Self, String> {
        Self::from_compiled_inner(compiled, component, project_root, false)
    }

    fn from_compiled_inner(
        compiled: &AgePackageCompilation,
        component: usize,
        project_root: Option<&Path>,
        include_nested: bool,
    ) -> Result<Self, String> {
        let observed = project_gaussian_splat(&compiled.description, component)
            .unwrap_or_else(ObservedGaussianSplat::default);
        let mut specs = Vec::with_capacity(observed.splats.len());
        let mut index_by_id = BTreeMap::new();
        for (id, cfg) in observed.splats {
            let source = cfg
                .source
                .as_deref()
                .map(|raw| resolve_splat_source(project_root, raw))
                .transpose()?;
            let preset = match cfg.preset {
                AvSplatPreset::Bonsai => SplatPreset::Bonsai,
                AvSplatPreset::Garden => SplatPreset::Garden,
                AvSplatPreset::Ring => SplatPreset::Ring,
                AvSplatPreset::Sculpture => SplatPreset::Sculpture,
            };
            let sort_mode = match cfg.sort_mode {
                AvSplatSortMode::GpuRadix => SplatSortMode::GpuRadix,
                AvSplatSortMode::None => SplatSortMode::None,
            };
            let spec = SplatSpec {
                id: id.clone(),
                source,
                preset,
                count: cfg.count,
                position: cfg.position,
                rotation: cfg.rotation,
                scale: cfg.scale,
                splat_scale: cfg.splat_scale,
                opacity_scale: cfg.opacity_scale,
                sh_degree: cfg.sh_degree,
                sort_mode,
                depth_test: cfg.depth_test,
                seed: cfg.seed,
            };
            spec.validate().map_err(|e| e.to_string())?;
            index_by_id.insert(id, specs.len());
            specs.push(spec);
        }
        let advanced_sim = include_nested
            .then(|| AdvancedSimState::from_compiled(compiled, component).ok())
            .flatten();
        Ok(Self {
            specs,
            index_by_id,
            advanced_sim,
        })
    }

    pub(super) fn synchronize(
        &mut self,
        projected: &mut ProjectedLightingEnv,
        elapsed: f32,
        dt: f32,
        pixels: [f32; 2],
    ) -> Result<(), String> {
        if let Some(adv) = &mut self.advanced_sim {
            adv.synchronize(projected, elapsed, dt, pixels)?;
        }
        projected.frame.set_splat_batches(self.specs.clone());
        Ok(())
    }

    pub(super) fn command(&mut self, cmd: &SplatCommand) -> Result<(), String> {
        match cmd {
            SplatCommand::SetSplatParams {
                id,
                splat_scale,
                opacity_scale,
                sort_mode,
                depth_test,
            } => {
                let &idx = self
                    .index_by_id
                    .get(id)
                    .ok_or_else(|| format!("splat3d `{id}` not found"))?;
                let spec = &mut self.specs[idx];
                spec.splat_scale = *splat_scale;
                spec.opacity_scale = *opacity_scale;
                spec.sort_mode = parse_sort_mode(sort_mode)?;
                spec.depth_test = *depth_test;
                spec.validate().map_err(|e| e.to_string())
            }
            SplatCommand::SetSplatPose {
                id,
                position,
                rotation,
                scale,
            } => {
                let &idx = self
                    .index_by_id
                    .get(id)
                    .ok_or_else(|| format!("splat3d `{id}` not found"))?;
                let spec = &mut self.specs[idx];
                spec.position = *position;
                spec.rotation = *rotation;
                spec.scale = *scale;
                spec.validate().map_err(|e| e.to_string())
            }
        }
    }

    pub(super) fn splat_count(&self, id: &str) -> Option<u32> {
        if id.is_empty() {
            self.specs.first().map(|s| s.count)
        } else {
            self.index_by_id
                .get(id)
                .and_then(|&idx| self.specs.get(idx))
                .map(|s| s.count)
        }
    }

    pub(super) fn set_params(
        &mut self,
        id: &str,
        splat_scale: f32,
        opacity_scale: f32,
        sort_mode: &str,
        depth_test: bool,
    ) -> Result<(), String> {
        let target = if id.is_empty() {
            self.specs
                .first()
                .map(|s| s.id.clone())
                .ok_or_else(|| "splat3d: no active splat batch".to_owned())?
        } else {
            id.to_owned()
        };
        self.command(&SplatCommand::SetSplatParams {
            id: target,
            splat_scale,
            opacity_scale,
            sort_mode: sort_mode.to_owned(),
            depth_test,
        })
    }

    pub(super) fn witness(&self, elapsed: f32) -> GaussianSplatWitness {
        let splats = self
            .specs
            .iter()
            .map(|s| {
                (
                    s.id.clone(),
                    SplatWitness {
                        preset: preset_label(s.preset),
                        count: s.count,
                        sort_mode: sort_label(s.sort_mode),
                        depth_test: s.depth_test,
                        splat_scale: s.splat_scale,
                        opacity_scale: s.opacity_scale,
                        position: s.position,
                        rotation: s.rotation,
                        scale: s.scale,
                    },
                )
            })
            .collect();
        GaussianSplatWitness {
            profile: CAP_AGE3D_GAUSSIAN_SPLAT,
            elapsed,
            splats,
        }
    }
}

impl LightingEnvSession {
    pub fn mount_gaussian_splat(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        project_root: PathBuf,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let session = AgeSession::open_gaussian_splat_modules(modules, entry).map_err(join)?;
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
        let mut gs = GaussianSplatState::from_compiled(
            session.compiled(),
            interaction.component,
            Some(&project_root),
        )?;
        gs.synchronize(&mut current, 0.0, 0.0, pixels)?;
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
        runtime
            .frame(None, &Default::default())
            .map_err(|e| e.to_string())?;
        mounted.gaussian_splat = Some(gs);
        Ok(mounted)
    }

    pub fn has_gaussian_splat(&self) -> bool {
        self.gaussian_splat.is_some()
    }

    pub fn gaussian_splat_witness(&self) -> Result<GaussianSplatWitness, String> {
        if let Some(w3) = &self.wave3 {
            return Ok(w3.gaussian_splat.witness(self.elapsed));
        }
        self.gaussian_splat
            .as_ref()
            .ok_or_else(|| "gaussian_splat: no active W3-4 state".to_owned())
            .map(|gs| gs.witness(self.elapsed))
    }

    pub fn gaussian_splat_command(
        &mut self,
        runtime: &mut SurfaceRuntime,
        command: &SplatCommand,
    ) -> Result<(), String> {
        if self.wave3.is_some() {
            return self.step_wave3(
                runtime,
                0.0,
                CameraControlInput::default(),
                Some(super::Wave3Command::GaussianSplat(command)),
                &[],
                None,
            );
        }
        self.step_gaussian_splat(runtime, 0.0, CameraControlInput::default(), Some(command), None)
    }

    pub(super) fn reset_gaussian_splat(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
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
        let mut gs = GaussianSplatState::from_compiled(
            compiled,
            profile.component,
            self.project_root.as_deref(),
        )?;
        gs.synchronize(&mut candidate, 0.0, 0.0, self.pixels)?;
        let uploads = publish(
            runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, 0.0,
        )?;
        runtime
            .frame(None, &Default::default())
            .map_err(|e| e.to_string())?;
        self.current = candidate;
        self.interaction = Some(profile);
        self.gaussian_splat = Some(gs);
        self.generation = next;
        self.mesh_uploads += uploads;
        self.elapsed = 0.0;
        Ok(())
    }

    pub(super) fn step_gaussian_splat(
        &mut self,
        runtime: &mut SurfaceRuntime,
        seconds: f32,
        input: CameraControlInput,
        command: Option<&SplatCommand>,
        dispatch: Option<Box<Dispatch<'_>>>,
    ) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        let elapsed = self.elapsed + seconds;
        if !seconds.is_finite() || seconds < 0.0 || !elapsed.is_finite() {
            return Err("gaussian_splat.step: elapsed must be finite and nonnegative".into());
        }
        let profile = self
            .interaction
            .as_ref()
            .ok_or("gaussian_splat: missing interaction profile")?;
        let mut gs = self
            .gaussian_splat
            .clone()
            .ok_or("gaussian_splat: no active W3-4 state")?;
        if let Some(command) = command {
            gs.command(command)?;
        }
        let limits = ExecLimits::default();
        let operation = || {
            let has_dispatch = dispatch.is_some();
            if let Some(events) = &profile.events {
                if let Some(dispatch) = dispatch {
                    dispatch(events, &limits)?;
                }
            }
            let mut candidate = if has_dispatch || self.current.time_varying {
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
            candidate.advance_camera(&self.current, input, seconds)?;
            gs.synchronize(&mut candidate, elapsed, seconds, self.pixels)?;
            let uploads = publish(
                runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, elapsed,
            )?;
            Ok((candidate, uploads))
        };
        let (candidate, uploads) = match &profile.events {
            Some(events) => events.transaction(&limits, operation),
            None => operation(),
        }?;
        runtime
            .frame(None, &Default::default())
            .map_err(|e| e.to_string())?;
        self.current = candidate;
        self.gaussian_splat = Some(gs);
        self.elapsed = elapsed;
        self.generation = next;
        self.mesh_uploads += uploads;
        Ok(())
    }
}
