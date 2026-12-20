//! Resident W3-2 state: GPU compute particles (`cs_init`/`cs_step` + soft depth fade)
//! and controlled custom WGSL materials with compile-error retain-last-good fallback.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use ace_av::age_package::{
    project_compute_shader, ComputeParticleBlend as AvComputeBlend,
    ComputeParticleMode as AvComputeMode, ComputeParticles3d, ComputeShaderCommand,
    CustomMaterial3d, CustomMaterialPreset as AvCustomPreset, ExecLimits, InteractionEventSession,
    ObservedComputeShader,
};
use ace_core::source::age_package::AgePackageCompilation;
use ace_core::source::age_resources::CAP_AGE3D_COMPUTE_CUSTOM_WGSL;
use agp::assets::ModelData;
use agp::core::composition::SurfaceId;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::procedural::{generate_primitive, PrimitiveKind, PrimitiveSpec};
use agp::render3d::{
    ComputeParticleBlend, ComputeParticleMode, ComputeParticlesDraw, ComputeParticlesSpec,
    CustomMaterialPreset, CustomMaterialSpec, MAX_COMPUTE_PARTICLES, MAX_CUSTOM_WGSL_BYTES,
};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::Serialize;

use super::large_scene::LargeSceneState;
use super::{
    join, project_interaction, publish, AgeSession, InteractionProfile, LightingEnvSession,
    PreparedLightingEnv, ProjectedLightingEnv,
};

type Dispatch<'a> = dyn FnOnce(&InteractionEventSession, &ExecLimits) -> Result<(), String> + 'a;

#[derive(Clone)]
struct ParticleEntry {
    spec: ComputeParticlesSpec,
    reset_epoch: u64,
    dispatches: u64,
}

#[derive(Clone)]
struct CustomMaterialEntry {
    id: String,
    model_data: Arc<ModelData>,
    mesh_key: (String, String),
    transform: Mat4,
    preset: CustomMaterialPreset,
    wgsl_fragment: String,
    color: [f32; 4],
    u0: [f32; 4],
    u1: [f32; 4],
    u2: [f32; 4],
    u3: [f32; 4],
    transparent: bool,
    double_sided: bool,
    compile_ok: bool,
    fallback_active: bool,
    compile_attempts: u64,
    compile_errors: u64,
    last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ComputeParticlesWitnessEntry {
    pub count: u32,
    pub mode: &'static str,
    pub soft_depth_range: f32,
    pub dispatches: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CustomMaterialWitnessEntry {
    pub preset: &'static str,
    pub compile_ok: bool,
    pub fallback_active: bool,
    pub compile_attempts: u64,
    pub compile_errors: u64,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ComputeShaderWitness {
    pub profile: &'static str,
    pub elapsed: f32,
    pub compute_particles: BTreeMap<String, ComputeParticlesWitnessEntry>,
    pub custom_materials: BTreeMap<String, CustomMaterialWitnessEntry>,
}

#[derive(Clone)]
pub(super) struct ComputeShaderState {
    particles: BTreeMap<String, ParticleEntry>,
    materials: BTreeMap<String, CustomMaterialEntry>,
    large_scene: Option<LargeSceneState>,
}

impl ComputeShaderState {
    pub(super) fn from_compiled(
        compiled: &AgePackageCompilation,
        component: usize,
    ) -> Result<Self, String> {
        Self::from_compiled_inner(compiled, component, true)
    }

    pub(super) fn from_compiled_flat(
        compiled: &AgePackageCompilation,
        component: usize,
    ) -> Result<Self, String> {
        Self::from_compiled_inner(compiled, component, false)
    }

    fn from_compiled_inner(
        compiled: &AgePackageCompilation,
        component: usize,
        include_nested: bool,
    ) -> Result<Self, String> {
        let observed = project_compute_shader(&compiled.description, component)
            .unwrap_or_else(ObservedComputeShader::default);

        let mut particles = BTreeMap::new();
        for (id, cfg) in observed.compute_particles {
            particles.insert(id.clone(), build_particle_entry(id, cfg)?);
        }

        let mut materials = BTreeMap::new();
        for (id, cfg) in observed.custom_materials {
            materials.insert(id.clone(), build_custom_entry(id, cfg)?);
        }

        let large_scene = include_nested
            .then(|| LargeSceneState::from_compiled(compiled, component).ok())
            .flatten();

        Ok(Self {
            particles,
            materials,
            large_scene,
        })
    }

    pub(super) fn synchronize(
        &mut self,
        projected: &mut ProjectedLightingEnv,
        elapsed: f32,
        dt: f32,
        pixels: [f32; 2],
    ) -> Result<(), String> {
        if let Some(large) = &mut self.large_scene {
            large.synchronize(projected, elapsed, pixels)?;
        }

        let draws: Vec<ComputeParticlesDraw> = self
            .particles
            .values()
            .map(|p| ComputeParticlesDraw {
                spec: p.spec.clone(),
                time: elapsed,
                dt,
                reset_epoch: p.reset_epoch,
            })
            .collect();

        let mut custom_specs = Vec::with_capacity(self.materials.len());
        for entry in self.materials.values() {
            projected
                .models
                .entry(entry.mesh_key.clone())
                .or_insert_with(|| (Arc::clone(&entry.model_data), 0, false));
            custom_specs.push(CustomMaterialSpec {
                id: entry.id.clone(),
                mesh: entry.mesh_key.clone(),
                model: entry.transform,
                preset: entry.preset,
                wgsl_fragment: entry.wgsl_fragment.clone(),
                color: entry.color,
                u0: entry.u0,
                u1: entry.u1,
                u2: entry.u2,
                u3: entry.u3,
                transparent: entry.transparent,
                double_sided: entry.double_sided,
            });
        }

        projected
            .frame
            .set_compute_and_custom(draws, custom_specs, elapsed);
        Ok(())
    }

    pub(super) fn command(&mut self, command: &ComputeShaderCommand) -> Result<(), String> {
        match command {
            ComputeShaderCommand::SetParticleCount { id, count } => {
                let entry = self
                    .particles
                    .get_mut(id)
                    .ok_or_else(|| format!("computeParticles3d `{id}` not found"))?;
                if *count == 0 || *count as usize > MAX_COMPUTE_PARTICLES {
                    return Err(format!(
                        "computeParticles3d `{id}` count must be in 1..={MAX_COMPUTE_PARTICLES}"
                    ));
                }
                entry.spec.count = *count;
                entry.reset_epoch = entry.reset_epoch.saturating_add(1);
                Ok(())
            }
            ComputeShaderCommand::SetParticleSoftRange {
                id,
                soft_depth_range,
            } => {
                let entry = self
                    .particles
                    .get_mut(id)
                    .ok_or_else(|| format!("computeParticles3d `{id}` not found"))?;
                if !soft_depth_range.is_finite() || *soft_depth_range < 0.0 {
                    return Err(format!(
                        "computeParticles3d `{id}` soft_depth_range must be finite and >= 0"
                    ));
                }
                entry.spec.soft_depth_range = *soft_depth_range;
                Ok(())
            }
            ComputeShaderCommand::SetCustomWgsl {
                id,
                wgsl_fragment,
                preset,
            } => {
                let entry = self
                    .materials
                    .get_mut(id)
                    .ok_or_else(|| format!("customMaterial3d `{id}` not found"))?;
                if wgsl_fragment.len() > MAX_CUSTOM_WGSL_BYTES {
                    return Err(format!(
                        "customMaterial3d `{id}` wgsl_fragment exceeds {MAX_CUSTOM_WGSL_BYTES} bytes"
                    ));
                }
                if let Some(p) = preset {
                    entry.preset = parse_preset(p)?;
                }
                entry.wgsl_fragment = wgsl_fragment.clone();
                Ok(())
            }
            ComputeShaderCommand::SetCustomUniforms { id, slot, value } => {
                let entry = self
                    .materials
                    .get_mut(id)
                    .ok_or_else(|| format!("customMaterial3d `{id}` not found"))?;
                if !value.iter().all(|v| v.is_finite()) {
                    return Err(format!("customMaterial3d `{id}` uniform must be finite"));
                }
                match slot {
                    0 => entry.u0 = *value,
                    1 => entry.u1 = *value,
                    2 => entry.u2 = *value,
                    3 => entry.u3 = *value,
                    _ => {
                        return Err(format!(
                            "customMaterial3d `{id}` uniform slot must be 0..=3"
                        ))
                    }
                }
                Ok(())
            }
        }
    }

    pub(super) fn refresh_gpu_status(
        &mut self,
        runtime: &mut SurfaceRuntime,
        surface: SurfaceId,
    ) -> Result<(), String> {
        runtime
            .with_scene3d_mut(surface, |scene, _| {
                for (id, entry) in &mut self.particles {
                    entry.dispatches = scene.mesh.compute_particles_dispatches(id);
                }
                for (id, entry) in &mut self.materials {
                    if let Some(status) = scene.mesh.custom_material_status(id, entry.preset) {
                        entry.compile_ok = status.compile_ok;
                        entry.fallback_active = status.fallback_active;
                        entry.compile_attempts = status.compile_attempts;
                        entry.compile_errors = status.compile_errors;
                        entry.last_error = status.last_error;
                    }
                }
            })
            .ok_or_else(|| "compute_shader: missing scene3d surface".to_owned())
    }

    pub(super) fn witness(&self, elapsed: f32) -> ComputeShaderWitness {
        ComputeShaderWitness {
            profile: CAP_AGE3D_COMPUTE_CUSTOM_WGSL,
            elapsed,
            compute_particles: self
                .particles
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        ComputeParticlesWitnessEntry {
                            count: v.spec.count,
                            mode: match v.spec.mode {
                                ComputeParticleMode::Points => "points",
                                ComputeParticleMode::SoftQuads => "soft_quads",
                            },
                            soft_depth_range: v.spec.soft_depth_range,
                            dispatches: v.dispatches,
                        },
                    )
                })
                .collect(),
            custom_materials: self
                .materials
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        CustomMaterialWitnessEntry {
                            preset: match v.preset {
                                CustomMaterialPreset::Custom => "custom",
                                CustomMaterialPreset::Toon => "toon",
                                CustomMaterialPreset::Water => "water",
                                CustomMaterialPreset::Hologram => "hologram",
                            },
                            compile_ok: v.compile_ok,
                            fallback_active: v.fallback_active,
                            compile_attempts: v.compile_attempts,
                            compile_errors: v.compile_errors,
                            last_error: v.last_error.clone(),
                        },
                    )
                })
                .collect(),
        }
    }
}

impl LightingEnvSession {
    pub fn mount_compute_shader(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        project_root: PathBuf,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let session = AgeSession::open_compute_shader_modules(modules, entry).map_err(join)?;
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
        let mut compute_shader =
            ComputeShaderState::from_compiled(session.compiled(), interaction.component)?;
        compute_shader.synchronize(&mut current, 0.0, 0.0, pixels)?;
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

        runtime.frame(None, &Default::default()).map_err(|e| e.to_string())?;
        compute_shader.refresh_gpu_status(runtime, mounted.surface)?;
        mounted.compute_shader = Some(compute_shader);
        Ok(mounted)
    }

    pub fn has_compute_shader(&self) -> bool {
        self.compute_shader.is_some()
    }

    pub fn compute_shader_witness(&self) -> Result<ComputeShaderWitness, String> {
        if let Some(w3) = &self.wave3 {
            return Ok(w3.compute_shader.witness(self.elapsed));
        }
        self.compute_shader
            .as_ref()
            .ok_or_else(|| "compute_shader: no active compute-shader state".to_owned())
            .map(|cs| cs.witness(self.elapsed))
    }

    pub fn compute_shader_command(
        &mut self,
        runtime: &mut SurfaceRuntime,
        command: &ComputeShaderCommand,
    ) -> Result<(), String> {
        if self.wave3.is_some() {
            return self.step_wave3(
                runtime,
                0.0,
                CameraControlInput::default(),
                Some(super::Wave3Command::ComputeShader(command)),
                &[],
                None,
            );
        }
        self.step_compute_shader(runtime, 0.0, CameraControlInput::default(), Some(command), None)
    }

    pub(super) fn reset_compute_shader(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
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
        let mut compute_shader = ComputeShaderState::from_compiled(compiled, profile.component)?;
        compute_shader.synchronize(&mut candidate, 0.0, 0.0, self.pixels)?;
        let uploads = publish(
            runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, 0.0,
        )?;
        runtime.frame(None, &Default::default()).map_err(|e| e.to_string())?;
        compute_shader.refresh_gpu_status(runtime, self.surface)?;
        self.current = candidate;
        self.interaction = Some(profile);
        self.compute_shader = Some(compute_shader);
        self.generation = next;
        self.mesh_uploads += uploads;
        self.elapsed = 0.0;
        Ok(())
    }

    pub(super) fn step_compute_shader(
        &mut self,
        runtime: &mut SurfaceRuntime,
        seconds: f32,
        input: CameraControlInput,
        command: Option<&ComputeShaderCommand>,
        dispatch: Option<Box<Dispatch<'_>>>,
    ) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        let elapsed = self.elapsed + seconds;
        if !seconds.is_finite() || seconds < 0.0 || !elapsed.is_finite() {
            return Err("compute_shader.step: elapsed must be finite and nonnegative".into());
        }
        let profile = self
            .interaction
            .as_ref()
            .ok_or("compute_shader: missing interaction profile")?;
        let mut compute_shader = self
            .compute_shader
            .clone()
            .ok_or("compute_shader: no active compute-shader state")?;
        if let Some(command) = command {
            compute_shader.command(command)?;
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
            compute_shader.synchronize(&mut candidate, elapsed, seconds, self.pixels)?;
            let uploads = publish(
                runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, elapsed,
            )?;
            Ok((candidate, uploads))
        };
        let (mut candidate, uploads) = match &profile.events {
            Some(events) => events.transaction(&limits, operation),
            None => operation(),
        }?;

        runtime.frame(None, &Default::default()).map_err(|e| e.to_string())?;
        compute_shader.refresh_gpu_status(runtime, self.surface)?;
        // Clear dt after the step's GPU compute pass so final screenshot capture doesn't double-step.
        if seconds > 0.0 {
            for draw in &mut candidate.frame.compute_particles {
                draw.dt = 0.0;
            }
            runtime
                .with_scene3d_mut(self.surface, |scene, gpu| {
                    scene.mesh.set_lighting_env_frame(gpu, Some(candidate.frame.clone()))
                })
                .ok_or_else(|| "compute_shader: missing scene3d surface".to_owned())?
                .map_err(|e| e.to_string())?;
        }

        self.current = candidate;
        self.compute_shader = Some(compute_shader);
        self.elapsed = elapsed;
        self.generation = next;
        self.mesh_uploads += uploads;
        Ok(())
    }
}

fn build_particle_entry(id: String, cfg: ComputeParticles3d) -> Result<ParticleEntry, String> {
    let spec = ComputeParticlesSpec {
        id,
        count: cfg.count,
        mode: match cfg.mode {
            AvComputeMode::Points => ComputeParticleMode::Points,
            AvComputeMode::SoftQuads => ComputeParticleMode::SoftQuads,
        },
        position: cfg.position,
        spread: cfg.spread,
        particle_size: cfg.particle_size,
        speed: cfg.speed,
        curl_strength: cfg.curl_strength,
        soft_depth_range: cfg.soft_depth_range,
        color_a: cfg.color_a,
        color_b: cfg.color_b,
        alpha: cfg.alpha,
        blending: match cfg.blending {
            AvComputeBlend::Additive => ComputeParticleBlend::Additive,
            AvComputeBlend::Alpha => ComputeParticleBlend::Alpha,
        },
        playing: cfg.playing,
        seed: cfg.seed,
    };
    spec.validate().map_err(|e| e.to_string())?;
    Ok(ParticleEntry {
        spec,
        reset_epoch: 1,
        dispatches: 0,
    })
}

fn build_custom_entry(id: String, cfg: CustomMaterial3d) -> Result<CustomMaterialEntry, String> {
    let prim = match cfg.kind.as_str() {
        "box" => PrimitiveKind::default_box(),
        "sphere" => PrimitiveKind::default_sphere(),
        "cylinder" => PrimitiveKind::default_cylinder(),
        "cone" => PrimitiveKind::default_cone(),
        "capsule" => PrimitiveKind::default_capsule(),
        "plane" => PrimitiveKind::default_plane(),
        "torus" => PrimitiveKind::default_torus(),
        other => return Err(format!("customMaterial3d `{id}` unsupported primitive `{other}`")),
    };
    let model = generate_primitive(&PrimitiveSpec::new(prim)).map_err(|e| e.to_string())?;
    let mesh_key = (model.source_sha256.clone(), model.meshes[0].name.clone());
    let rot = Quat::from_euler(
        EulerRot::YXZ,
        cfg.rotation[1].to_radians(),
        cfg.rotation[0].to_radians(),
        cfg.rotation[2].to_radians(),
    );
    let transform = Mat4::from_scale_rotation_translation(
        Vec3::from_array(cfg.scale),
        rot,
        Vec3::from_array(cfg.position),
    );
    Ok(CustomMaterialEntry {
        id,
        model_data: Arc::new(model),
        mesh_key,
        transform,
        preset: match cfg.preset {
            AvCustomPreset::Custom => CustomMaterialPreset::Custom,
            AvCustomPreset::Toon => CustomMaterialPreset::Toon,
            AvCustomPreset::Water => CustomMaterialPreset::Water,
            AvCustomPreset::Hologram => CustomMaterialPreset::Hologram,
        },
        wgsl_fragment: cfg.wgsl_fragment,
        color: cfg.color,
        u0: cfg.u0,
        u1: cfg.u1,
        u2: cfg.u2,
        u3: cfg.u3,
        transparent: cfg.transparent,
        double_sided: cfg.double_sided,
        compile_ok: true,
        fallback_active: false,
        compile_attempts: 0,
        compile_errors: 0,
        last_error: None,
    })
}

fn parse_preset(name: &str) -> Result<CustomMaterialPreset, String> {
    match name {
        "custom" => Ok(CustomMaterialPreset::Custom),
        "toon" => Ok(CustomMaterialPreset::Toon),
        "water" => Ok(CustomMaterialPreset::Water),
        "hologram" => Ok(CustomMaterialPreset::Hologram),
        other => Err(format!("unknown customMaterial3d preset `{other}`")),
    }
}
