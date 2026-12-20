//! Wave 3 unified AV / AC / A2R three-backend runtime host (`PLAN-190`).
//!
//! Composes W3-1 (`LargeSceneState`), W3-2 (`ComputeShaderState`), W3-3
//! (`AdvancedSimState`), and W3-4 (`GaussianSplatState`) without duplicating
//! nested sub-states so mixed Track A & Track B flagship showcases run
//! bit-identically across AV, AC (`AcAssetModule`), and A2R (`A2rAssetModule`).

use std::path::{Path, PathBuf};

use ace_av::age_package::{
    AdvancedSimCommand, ComputeShaderCommand, ExecLimits, InteractionEventSession,
    LargeSceneCommand, SplatCommand,
};
use ace_core::source::age_package::AgePackageCompilation;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::CameraControlInput;
use glam::{Mat4, Vec3};
use serde::Serialize;

#[cfg(windows)]
use crate::ac_asset::{AcAssetGuest, AcAssetModule, AssetProfile};
#[cfg(windows)]
use crate::a2r_asset::{A2rAssetGuest, A2rAssetModule};

use super::advanced_sim::{AdvancedSimState, AdvancedSimWitness};
use super::compute_shader::{ComputeShaderState, ComputeShaderWitness};
use super::gaussian_splat::{GaussianSplatState, GaussianSplatWitness};
use super::large_scene::{LargeSceneState, LargeSceneWitness};
#[cfg(windows)]
use super::wave2::verify_emitter_textures;
use super::wave2::{av_transaction, EventWriter, Events, ProjectionContext};
use super::{
    join, project_interaction, publish, AgeSession, InteractionProfile, LightingEnvSession,
    PreparedLightingEnv, ProjectedLightingEnv,
};

type Dispatch<'a> = dyn FnOnce(&InteractionEventSession, &ExecLimits) -> Result<(), String> + 'a;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave3SceneProfile {
    Unified,
    LargeScene,
    ComputeShader,
    AdvancedSim,
    GaussianSplat,
}

impl Wave3SceneProfile {
    fn open_session(self, modules: &[(String, String)], entry: &str) -> Result<AgeSession, Vec<String>> {
        match self {
            Self::Unified => AgeSession::open_wave3_modules(modules, entry),
            Self::LargeScene => AgeSession::open_large_scene_modules(modules, entry),
            Self::ComputeShader => AgeSession::open_compute_shader_modules(modules, entry),
            Self::AdvancedSim => AgeSession::open_advanced_sim_modules(modules, entry),
            Self::GaussianSplat => AgeSession::open_gaussian_splat_modules(modules, entry),
        }
    }
}

#[cfg(windows)]
pub enum Wave3Module<'a> {
    Ac {
        directory: &'a Path,
        prebuilt: bool,
        profile: Wave3SceneProfile,
    },
    A2r {
        directory: &'a Path,
        prebuilt: bool,
        profile: Wave3SceneProfile,
    },
}

pub enum Wave3Command<'a> {
    LargeScene(&'a LargeSceneCommand),
    ComputeShader(&'a ComputeShaderCommand),
    AdvancedSim(&'a AdvancedSimCommand),
    GaussianSplat(&'a SplatCommand),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Wave3Witness {
    pub profile: &'static str,
    pub elapsed: f32,
    pub large_scene: LargeSceneWitness,
    pub compute_shader: ComputeShaderWitness,
    pub advanced_sim: AdvancedSimWitness,
    pub gaussian_splat: GaussianSplatWitness,
}

#[derive(Clone)]
pub(super) struct Wave3State {
    pub(super) profile_kind: Wave3SceneProfile,
    pub(super) large_scene: LargeSceneState,
    pub(super) compute_shader: ComputeShaderState,
    pub(super) advanced_sim: AdvancedSimState,
    pub(super) gaussian_splat: GaussianSplatState,
    pub(super) base_lighting: Option<(Vec<f32>, Option<f32>, Option<f32>)>,
}

impl Wave3State {
    pub(super) fn from_compiled(
        compiled: &AgePackageCompilation,
        component: usize,
        project_root: Option<&Path>,
        profile_kind: Wave3SceneProfile,
    ) -> Result<Self, String> {
        Ok(Self {
            profile_kind,
            large_scene: LargeSceneState::from_compiled(compiled, component)?,
            compute_shader: ComputeShaderState::from_compiled_flat(compiled, component)?,
            advanced_sim: AdvancedSimState::from_compiled_flat(compiled, component)?,
            gaussian_splat: GaussianSplatState::from_compiled_flat(
                compiled,
                component,
                project_root,
            )?,
            base_lighting: None,
        })
    }

    pub(super) fn apply_night_mood(
        &mut self,
        candidate: &mut ProjectedLightingEnv,
        night_factor: f32,
    ) {
        let nf = night_factor.clamp(0.0, 1.0);
        let (dir_bases, hemi_base, sky_base) = self.base_lighting.get_or_insert_with(|| {
            (
                candidate.frame.directionals.iter().map(|d| d.energy).collect(),
                candidate.frame.hemisphere.as_ref().map(|h| h.energy),
                candidate.frame.sky.as_ref().map(|s| s.exposure),
            )
        });
        for (idx, d) in candidate.frame.directionals.iter_mut().enumerate() {
            let base = dir_bases.get(idx).copied().unwrap_or(d.energy);
            d.energy = base * (1.0 - 0.80 * nf);
        }
        if let (Some(hemi), Some(base)) = (&mut candidate.frame.hemisphere, *hemi_base) {
            hemi.energy = base * (1.0 - 0.65 * nf);
        }
        if let (Some(sky), Some(base)) = (&mut candidate.frame.sky, *sky_base) {
            sky.exposure = base * (1.0 - 0.60 * nf);
        }
        if nf > 0.01 {
            for light in &mut candidate.frame.clustered_lights {
                light.energy *= 1.0 + 1.55 * nf;
            }
        }
    }

    pub(super) fn synchronize(
        &mut self,
        projected: &mut ProjectedLightingEnv,
        elapsed: f32,
        dt: f32,
        pixels: [f32; 2],
    ) -> Result<(), String> {
        self.large_scene.synchronize(projected, elapsed, pixels)?;
        self.compute_shader
            .synchronize(projected, elapsed, dt, pixels)?;
        self.advanced_sim
            .synchronize(projected, elapsed, dt, pixels)?;
        self.gaussian_splat
            .synchronize(projected, elapsed, dt, pixels)?;
        Ok(())
    }

    pub(super) fn command(&mut self, command: Wave3Command<'_>) -> Result<(), String> {
        match command {
            Wave3Command::LargeScene(cmd) => self.large_scene.command(cmd),
            Wave3Command::ComputeShader(cmd) => self.compute_shader.command(cmd),
            Wave3Command::AdvancedSim(cmd) => self.advanced_sim.command(cmd),
            Wave3Command::GaussianSplat(cmd) => self.gaussian_splat.command(cmd),
        }
    }

    pub(super) fn witness(&self, elapsed: f32) -> Wave3Witness {
        Wave3Witness {
            profile: "age3d.wave3.v1",
            elapsed,
            large_scene: self.large_scene.witness(),
            compute_shader: self.compute_shader.witness(elapsed),
            advanced_sim: self.advanced_sim.witness(elapsed),
            gaussian_splat: self.gaussian_splat.witness(elapsed),
        }
    }
}

pub struct PreparedWave3 {
    prepared: PreparedLightingEnv,
    profile_kind: Wave3SceneProfile,
}

impl PreparedWave3 {
    pub fn prepare_av(
        modules: &[(String, String)],
        entry: &str,
        project_root: PathBuf,
        profile_kind: Wave3SceneProfile,
        pixels: [f32; 2],
        eye: Vec3,
        vp: Mat4,
    ) -> Result<Self, String> {
        let session = profile_kind.open_session(modules, entry).map_err(join)?;
        let interaction =
            InteractionProfile::open(session.compiled(), modules, session.scene_capabilities())?;
        let current = project_interaction(
            &interaction,
            session.compiled(),
            None,
            Some(&project_root),
            pixels,
            eye,
            vp,
            None,
        )?;
        // Validate Wave 3 state eagerly before allocating GPU surface.
        let _ = Wave3State::from_compiled(
            session.compiled(),
            interaction.component,
            Some(&project_root),
            profile_kind,
        )?;
        Ok(Self {
            prepared: PreparedLightingEnv {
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
            },
            profile_kind,
        })
    }

    #[cfg(windows)]
    pub fn prepare_module(
        modules: &[(String, String)],
        entry: &str,
        project_root: PathBuf,
        module: Wave3Module<'_>,
        pixels: [f32; 2],
        eye: Vec3,
        vp: Mat4,
    ) -> Result<Self, String> {
        let (directory, prebuilt, scene_profile) = match &module {
            Wave3Module::Ac {
                directory,
                prebuilt,
                profile,
            }
            | Wave3Module::A2r {
                directory,
                prebuilt,
                profile,
            } => (*directory, *prebuilt, *profile),
        };
        if prebuilt && !directory.is_dir() {
            return Err(format!(
                "wave3.prebuilt: missing module directory {}",
                directory.display(),
            ));
        }
        let session = scene_profile.open_session(modules, entry).map_err(join)?;
        let compiled = session.compiled();
        let component = InteractionProfile::component(compiled)?;
        let node = &compiled.description.components[component].name;
        let profile = InteractionProfile {
            component,
            events: None,
        };
        let projection = ProjectionContext {
            compiled,
            profile: &profile,
            root: Some(&project_root),
            pixels,
            eye,
            vp,
            previous: None,
        };
        let asset_profile = AssetProfile::Wave3;
        let (ac, a2r, current) = match module {
            Wave3Module::Ac {
                directory,
                prebuilt,
                ..
            } => {
                let module = if prebuilt {
                    AcAssetModule::load_with_node(
                        modules.to_vec(),
                        entry,
                        directory,
                        asset_profile,
                        Some(node),
                    )
                } else {
                    AcAssetModule::build_authored(
                        modules.to_vec(),
                        entry,
                        directory,
                        asset_profile,
                        Some(node),
                        None,
                    )
                }
                .map_err(|e| e.to_string())?;
                let guest = AcAssetGuest::open(module, &project_root, &compiled.description)
                    .map_err(|e| e.to_string())?;
                let current = projection.project(&Events::Ac(&guest), None)?;
                (Some(guest), None, current)
            }
            Wave3Module::A2r {
                directory,
                prebuilt,
                ..
            } => {
                let module = if prebuilt {
                    A2rAssetModule::load(modules.to_vec(), entry, directory, asset_profile)
                } else {
                    A2rAssetModule::build_with_node_and_exports(
                        modules.to_vec(),
                        entry,
                        Some(node),
                        directory,
                        asset_profile,
                        None,
                        &[],
                    )
                }?;
                let guest = A2rAssetGuest::open(module, &project_root)?;
                let current = projection.project(&Events::A2r(&guest), None)?;
                (None, Some(guest), current)
            }
        };
        let module_sha256 = ac
            .as_ref()
            .map(AcAssetGuest::module_sha256)
            .or_else(|| a2r.as_ref().map(A2rAssetGuest::module_sha256))
            .ok_or("wave3.receipt: missing native module identity")?;
        verify_emitter_textures(directory, entry, prebuilt, module_sha256, None)?;
        let _ = Wave3State::from_compiled(
            compiled,
            component,
            Some(&project_root),
            scene_profile,
        )?;
        Ok(Self {
            prepared: PreparedLightingEnv {
                session,
                ac,
                a2r,
                project_root: Some(project_root),
                current,
                interaction: Some(profile),
                wave2_life_ticks: false,
                wave2_effects: None,
            },
            profile_kind: scene_profile,
        })
    }

    pub fn mount(
        self,
        runtime: &mut SurfaceRuntime,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<LightingEnvSession, String> {
        let mut prepared = self.prepared;
        let component = prepared
            .interaction
            .as_ref()
            .ok_or("wave3: missing interaction profile")?
            .component;
        let mut w3 = Wave3State::from_compiled(
            prepared.session.compiled(),
            component,
            prepared.project_root.as_deref(),
            self.profile_kind,
        )?;
        w3.synchronize(&mut prepared.current, 0.0, 0.0, pixels)?;
        let mut mounted = prepared.mount(runtime, pixels, default_eye, default_vp)?;
        runtime
            .frame(None, &Default::default())
            .map_err(|e| e.to_string())?;
        w3.compute_shader
            .refresh_gpu_status(runtime, mounted.surface)?;
        mounted.wave2 = None;
        mounted.wave3 = Some(w3);
        Ok(mounted)
    }
}

impl LightingEnvSession {
    pub fn has_wave3(&self) -> bool {
        self.wave3.is_some()
    }

    pub fn wave3_witness(&self) -> Result<Wave3Witness, String> {
        self.wave3
            .as_ref()
            .ok_or_else(|| "wave3: no active Wave 3 state".to_owned())
            .map(|w3| w3.witness(self.elapsed))
    }

    pub(super) fn reset_wave3(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        let compiled = self.session.compiled();
        let root = self.project_root.as_deref();
        let profile_kind = self
            .wave3
            .as_ref()
            .map_or(Wave3SceneProfile::Unified, |w| w.profile_kind);

        #[cfg(windows)]
        let ac = self
            .ac
            .as_ref()
            .map(|guest| {
                guest
                    .reopen(root.unwrap_or(Path::new(".")), &compiled.description)
                    .map_err(|error| error.to_string())
            })
            .transpose()?;
        #[cfg(windows)]
        let a2r = self
            .a2r
            .as_ref()
            .map(|guest| guest.reopen(root.unwrap_or(Path::new("."))))
            .transpose()?;

        let native = self.backend() != "av";
        let profile = if native {
            InteractionProfile {
                component: InteractionProfile::component(compiled)?,
                events: None,
            }
        } else {
            InteractionProfile::open(
                compiled,
                self.session.scene_modules(),
                self.session.scene_capabilities(),
            )?
        };

        #[allow(unused_mut)]
        let mut events = Events::Av(&profile);
        #[cfg(windows)]
        if let Some(guest) = &ac {
            events = Events::Ac(guest);
        } else if let Some(guest) = &a2r {
            events = Events::A2r(guest);
        }
        let projection = ProjectionContext {
            compiled,
            profile: &profile,
            root,
            pixels: self.pixels,
            eye: self.default_eye,
            vp: self.default_vp,
            previous: Some(&self.current),
        };
        let mut current = projection.project(&events, None)?;
        let mut w3 = Wave3State::from_compiled(compiled, profile.component, root, profile_kind)?;
        w3.synchronize(&mut current, 0.0, 0.0, self.pixels)?;
        let uploads = publish(
            runtime, self.surface, &current, &mut self.entity_layer, &self.poses, 0.0,
        )?;
        runtime
            .frame(None, &Default::default())
            .map_err(|e| e.to_string())?;
        w3.compute_shader.refresh_gpu_status(runtime, self.surface)?;

        self.current = current;
        self.interaction = Some(profile);
        self.wave3 = Some(w3);
        self.elapsed = 0.0;
        self.generation = next;
        self.mesh_uploads += uploads;
        #[cfg(windows)]
        {
            self.ac = ac;
            self.a2r = a2r;
        }
        Ok(())
    }

    pub(super) fn step_wave3(
        &mut self,
        runtime: &mut SurfaceRuntime,
        seconds: f32,
        input: CameraControlInput,
        command: Option<Wave3Command<'_>>,
        messages: &[&str],
        dispatch: Option<Box<Dispatch<'_>>>,
    ) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        let elapsed = self.elapsed + seconds;
        if !seconds.is_finite() || seconds < 0.0 || !elapsed.is_finite() {
            return Err("wave3.step: elapsed must be finite and nonnegative".into());
        }
        let profile = self
            .interaction
            .as_ref()
            .ok_or("wave3: missing interaction profile")?;
        let mut w3 = self
            .wave3
            .clone()
            .ok_or("wave3: no active Wave 3 state")?;
        if let Some(cmd) = command {
            w3.command(cmd)?;
        }

        let projection = ProjectionContext {
            compiled: self.session.compiled(),
            profile,
            root: self.project_root.as_deref(),
            pixels: self.pixels,
            eye: self.default_eye,
            vp: self.default_vp,
            previous: Some(&self.current),
        };
        let current = &self.current;
        let surface = self.surface;
        let pixels = self.pixels;
        let follow_target = self.follow_target_override;
        let dynamic_poses = &self.poses.world;
        let night_factor = self.night_factor;
        let fov_override = self.camera_fov_override;
        let eye_y_offset = self.camera_eye_y_offset;
        let ots_offset = self.camera_ots_offset;
        let distance_override = self.camera_distance_override;
        let terrain_clearance = self.camera_terrain_clearance;
        let directional_shadow = self.directional_shadow;
        let stylized_cel_rim = self.stylized_cel_rim;
        let pmrem_ibl = self.pmrem_ibl;
        let world_weathering = self.world_weathering;
        let camera_view_fov_override = self.camera_view_fov_override;
        let primitive_triplanar_scale = self.primitive_triplanar_scale;
        let postfx_override = self.postfx_override;
        let dynamic_point_lights = &self.dynamic_point_lights;

        let mut dispatch_slot = dispatch;
        let mut operation = |writer: &mut EventWriter<'_>| {
            let mut changed = false;
            for message in messages {
                changed |= projection.dispatch(writer, message, &[], true)?;
            }
            if let Some(dis) = dispatch_slot.take() {
                if let EventWriter::Av(av_profile) = writer {
                    if let Some(events) = &av_profile.events {
                        dis(events, &ExecLimits::default())?;
                        changed = true;
                    }
                }
            }
            let mut candidate = if changed || current.time_varying {
                projection.project(&writer.reader(), (elapsed > 0.0).then_some(elapsed))?
            } else {
                current.clone()
            };
            if let Some(target) = follow_target {
                candidate.camera_target = target;
            }
            candidate.advance_camera_with_overrides(
                current,
                input,
                seconds,
                eye_y_offset,
                fov_override,
            )?;
            if ots_offset != Vec3::ZERO || distance_override.is_some() || terrain_clearance > 0.0 {
                let floor_y = w3
                    .large_scene
                    .terrain_height_at(candidate.camera.eye.x, candidate.camera.eye.z);
                candidate.apply_ots_spring_arm(
                    ots_offset,
                    distance_override,
                    floor_y,
                    terrain_clearance,
                );
            }
            w3.synchronize(&mut candidate, elapsed, seconds, pixels)?;
            w3.apply_night_mood(&mut candidate, night_factor);
            LightingEnvSession::apply_frame_overrides(
                directional_shadow,
                stylized_cel_rim,
                pmrem_ibl,
                world_weathering,
                camera_view_fov_override,
                primitive_triplanar_scale,
                postfx_override,
                dynamic_point_lights,
                &mut candidate,
            );
            LightingEnvSession::apply_pose_map(dynamic_poses, &mut candidate);
            let uploads = publish(
                runtime, surface, &candidate, &mut self.entity_layer, &self.poses, elapsed,
            )?;
            Ok((candidate, uploads))
        };

        #[cfg(windows)]
        let result = match (&mut self.ac, &mut self.a2r) {
            (Some(guest), _) => {
                guest.with_wave2_checkpoint(|guest| operation(&mut EventWriter::Ac(guest)))
            }
            (_, Some(guest)) => {
                guest.with_wave2_checkpoint(|guest| operation(&mut EventWriter::A2r(guest)))
            }
            _ => av_transaction(profile, operation),
        };
        #[cfg(not(windows))]
        let result = av_transaction(profile, operation);

        let (candidate, uploads) = result?;
        runtime
            .frame(None, &Default::default())
            .map_err(|e| e.to_string())?;
        w3.compute_shader.refresh_gpu_status(runtime, self.surface)?;
        self.current = candidate;
        self.wave3 = Some(w3);
        self.elapsed = elapsed;
        self.generation = next;
        self.mesh_uploads += uploads;
        Ok(())
    }
}
