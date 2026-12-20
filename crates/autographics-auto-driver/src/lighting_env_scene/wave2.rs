use ace_av::age_package::{EffectsCommand, PhysicsCommand};
use ace_core::source::age_package::{w2::SceneEventArg, AgeSceneElement};
use ace_core::source::age_resources::{CAP_AGE3D_PARTICLES_SKINNING, CAP_AGE3D_RAPIER_PHYSICS};

use super::physics::{body_ref, message, PhysicsObservation, PhysicsProjection};
use super::*;

#[cfg(windows)]
#[derive(Clone, Copy)]
pub enum Wave2SceneProfile {
    Unified,
    InteractionCamera,
    Physics,
    Effects,
}

#[cfg(windows)]
pub enum Wave2Module<'a> {
    Ac {
        directory: &'a Path,
        prebuilt: bool,
        profile: Wave2SceneProfile,
    },
    A2r {
        directory: &'a Path,
        prebuilt: bool,
        profile: Wave2SceneProfile,
    },
}

#[derive(Default)]
pub(super) struct SessionState {
    life_ticks: bool,
}

pub(super) fn has_physics(compiled: &AgePackageCompilation, index: usize) -> bool {
    compiled.description.components[index]
        .scene
        .iter()
        .any(|row| matches!(row.element, AgeSceneElement::Physics3d(_)))
}

pub(super) fn initialize(
    session: &AgeSession,
    interaction: Option<&InteractionProfile>,
    projected: &mut ProjectedLightingEnv,
    root: Option<&Path>,
    life_ticks: bool,
    prepared_effects: Option<EffectsScene>,
) -> Result<
    (
        Option<SessionState>,
        Option<PhysicsScene>,
        Option<EffectsScene>,
    ),
    String,
> {
    if !session
        .scene_capabilities()
        .contains(&CAP_AGE3D_RAPIER_PHYSICS)
        || !session
            .scene_capabilities()
            .contains(&CAP_AGE3D_PARTICLES_SKINNING)
    {
        return Ok((None, None, None));
    }
    let profile = interaction.ok_or("wave2.scene: missing interaction profile")?;
    let compiled = session.compiled();
    let physics = has_physics(compiled, profile.component)
        .then(|| PhysicsScene::from_projected(compiled, profile.component, projected))
        .transpose()?;
    if projected.physics_camera_heading.is_some() {
        let authored = projected.clone();
        projected.advance_camera(&authored, CameraControlInput::default(), 0.0)?;
    }
    let effects = match prepared_effects {
        Some(effects) => Some(effects),
        None if projected.effect_projection.is_some() => {
            Some(EffectsScene::from_projected(projected, root)?)
        }
        None => None,
    };
    Ok((
        Some(SessionState {
            life_ticks,
            ..Default::default()
        }),
        physics,
        effects,
    ))
}

pub(super) struct ProjectionContext<'a> {
    pub compiled: &'a AgePackageCompilation,
    pub profile: &'a InteractionProfile,
    pub root: Option<&'a Path>,
    pub pixels: [f32; 2],
    pub eye: Vec3,
    pub vp: Mat4,
    pub previous: Option<&'a ProjectedLightingEnv>,
}

impl ProjectionContext<'_> {
    #[cfg(windows)]
    pub(super) fn native(
        &self,
        time: Option<f32>,
        read: impl Fn(&str, &str, Option<usize>) -> Result<ace_av_core::contract::Value, String>,
        batch: impl FnMut(&str, &str, usize, f32, usize) -> Result<Vec<Vec<f32>>, String>,
    ) -> Result<ProjectedLightingEnv, String> {
        let description = &self.compiled.description;
        let index = self.profile.component;
        let observed = project_lighting_env(description, index, time, &read, batch)?;
        let models = project_interaction_models(description, index, read)?;
        build_interaction(
            self.compiled,
            index,
            observed,
            models,
            self.root,
            self.pixels,
            self.eye,
            self.vp,
            self.previous,
        )
    }

    pub(super) fn project(
        &self,
        reader: &Events<'_>,
        time: Option<f32>,
    ) -> Result<ProjectedLightingEnv, String> {
        match reader {
            Events::Av(profile) => project_interaction(
                profile,
                self.compiled,
                time,
                self.root,
                self.pixels,
                self.eye,
                self.vp,
                self.previous,
            ),
            #[cfg(windows)]
            Events::Ac(guest) => {
                let state = guest.state();
                self.native(
                    time,
                    |row, attr, axis| state.scene_value(row, attr, axis),
                    |row, attr, len, t, width| state.batch_values(row, attr, len, t, width),
                )
            }
            #[cfg(windows)]
            Events::A2r(guest) => self.native(
                time,
                |row, attr, axis| guest.scene_value(row, attr, axis),
                |row, attr, len, t, width| guest.batch_values(row, attr, len, t, width),
            ),
        }
    }

    pub(super) fn dispatch(
        &self,
        events: &mut EventWriter<'_>,
        message: &str,
        args: &[SceneEventArg<'_>],
        required: bool,
    ) -> Result<bool, String> {
        let checked = &self.compiled.description.components[self.profile.component];
        if !checked
            .handler_msgs
            .iter()
            .any(|handler| handler == message)
        {
            return if required {
                Err(format!("wave2.message: unknown message {message:?}"))
            } else {
                Ok(false)
            };
        }
        events.dispatch(message, args)?;
        Ok(true)
    }
}

pub(super) enum Events<'a> {
    Av(&'a InteractionProfile),
    #[cfg(windows)]
    Ac(&'a AcAssetGuest),
    #[cfg(windows)]
    A2r(&'a A2rAssetGuest),
}

pub(super) enum EventWriter<'a> {
    Av(&'a InteractionProfile),
    #[cfg(windows)]
    Ac(&'a mut AcAssetGuest),
    #[cfg(windows)]
    A2r(&'a mut A2rAssetGuest),
}

impl EventWriter<'_> {
    pub(super) fn reader(&self) -> Events<'_> {
        match self {
            Self::Av(profile) => Events::Av(profile),
            #[cfg(windows)]
            Self::Ac(guest) => Events::Ac(guest),
            #[cfg(windows)]
            Self::A2r(guest) => Events::A2r(guest),
        }
    }

    pub(super) fn dispatch(&mut self, message: &str, args: &[SceneEventArg<'_>]) -> Result<(), String> {
        match self {
            Self::Av(profile) => {
                let events = profile
                    .events
                    .as_ref()
                    .ok_or("wave2.message: missing resident events")?;
                if args.is_empty() {
                    events.send(message, &ExecLimits::default())
                } else {
                    events.dispatch_scene(message, args, &ExecLimits::default())
                }
            }
            #[cfg(windows)]
            Self::Ac(guest) => guest
                .dispatch_scene_event(message, args)
                .map_err(|e| e.to_string()),
            #[cfg(windows)]
            Self::A2r(guest) => guest
                .dispatch_scene_event(message, args)
                .map_err(|e| e.to_string()),
        }
    }
}

pub(super) fn av_transaction<T>(
    profile: &InteractionProfile,
    operation: impl FnOnce(&mut EventWriter<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let operation = || operation(&mut EventWriter::Av(profile));
    match profile.events.as_ref() {
        Some(events) => events.transaction(&ExecLimits::default(), operation),
        None => operation(),
    }
}

#[derive(Default)]
pub(super) struct Wave2Input<'a> {
    pub seconds: f32,
    pub camera: CameraControlInput,
    pub physics: &'a [PhysicsCommand],
    pub effects: Option<&'a EffectsCommand>,
    pub messages: &'a [&'a str],
    pub pointer: Option<(&'a str, &'a [SceneEventArg<'a>])>,
}

#[cfg(windows)]
#[derive(serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct TextureReceipt {
    module_sha256: String,
    emitters: BTreeMap<String, String>,
}

#[cfg(windows)]
pub(super) fn verify_emitter_textures(
    directory: &Path,
    entry: &str,
    prebuilt: bool,
    module_sha256: &str,
    effects: Option<&EffectsScene>,
) -> Result<(), String> {
    let path = directory.join(format!("{entry}.wave2-textures.json"));
    let receipt = TextureReceipt {
        module_sha256: module_sha256.into(),
        emitters: effects
            .map(EffectsScene::emitter_texture_digests)
            .unwrap_or_default(),
    };
    if prebuilt {
        let bytes = fs::read(&path)
            .map_err(|error| format!("wave2.texture-receipt: {}: {error}", path.display()))?;
        let expected: TextureReceipt = serde_json::from_slice(&bytes)
            .map_err(|error| format!("wave2.texture-receipt: {error}"))?;
        if expected != receipt {
            return Err(
                "wave2.texture-receipt: emitter assets differ from the prebuilt module".into(),
            );
        }
    } else {
        let json = serde_json::to_vec_pretty(&receipt).map_err(|error| error.to_string())?;
        fs::write(path, json).map_err(|error| error.to_string())?;
    }
    Ok(())
}

impl PreparedLightingEnv {
    pub fn prepare_wave2(
        modules: &[(String, String)],
        entry: &str,
        project_root: PathBuf,
        pixels: [f32; 2],
        eye: Vec3,
        vp: Mat4,
    ) -> Result<Self, String> {
        let session = AgeSession::open_wave2_modules(modules, entry).map_err(join)?;
        let profile =
            InteractionProfile::open(session.compiled(), modules, session.scene_capabilities())?;
        let projection = ProjectionContext {
            compiled: session.compiled(),
            profile: &profile,
            root: Some(&project_root),
            pixels,
            eye,
            vp,
            previous: None,
        };
        let current = projection.project(&Events::Av(&profile), None)?;
        Ok(Self {
            session,
            #[cfg(windows)]
            ac: None,
            #[cfg(windows)]
            a2r: None,
            project_root: Some(project_root),
            current,
            interaction: Some(profile),
            wave2_life_ticks: true,
            wave2_effects: None,
        })
    }

    #[cfg(windows)]
    pub fn prepare_wave2_module(
        modules: &[(String, String)],
        entry: &str,
        project_root: PathBuf,
        module: Wave2Module<'_>,
        pixels: [f32; 2],
        eye: Vec3,
        vp: Mat4,
    ) -> Result<Self, String> {
        let (directory, prebuilt, scene_profile) = match &module {
            Wave2Module::Ac {
                directory,
                prebuilt,
                profile,
            }
            | Wave2Module::A2r {
                directory,
                prebuilt,
                profile,
            } => (*directory, *prebuilt, *profile),
        };
        // Native producers share the Wave 2 ABI. Admit the authoring profile
        // through the same checked source entry as the matching AV player.
        match scene_profile {
            Wave2SceneProfile::Unified => {}
            Wave2SceneProfile::InteractionCamera => {
                AgeSession::open_interaction_camera_modules(modules, entry).map_err(join)?;
            }
            Wave2SceneProfile::Physics => {
                AgeSession::open_physics_modules(modules, entry).map_err(join)?;
            }
            Wave2SceneProfile::Effects => {
                AgeSession::open_effects_modules(modules, entry).map_err(join)?;
            }
        }
        if prebuilt && !directory.is_dir() {
            return Err(format!(
                "wave2.prebuilt: missing module directory {}",
                directory.display(),
            ));
        }
        let session = AgeSession::open_wave2_modules(modules, entry).map_err(join)?;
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
        let asset_profile = AssetProfile::Wave2;
        let (ac, a2r, mut current) = match module {
            Wave2Module::Ac {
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
            Wave2Module::A2r {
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
            .ok_or("wave2.texture-receipt: missing native module identity")?;
        let wave2_effects = current
            .effect_projection
            .is_some()
            .then(|| EffectsScene::from_projected(&mut current, Some(&project_root)))
            .transpose()?;
        verify_emitter_textures(
            directory,
            entry,
            prebuilt,
            module_sha256,
            wave2_effects.as_ref(),
        )?;
        Ok(Self {
            session,
            ac,
            a2r,
            project_root: Some(project_root),
            current,
            interaction: Some(profile),
            wave2_life_ticks: matches!(scene_profile, Wave2SceneProfile::Unified),
            wave2_effects,
        })
    }
}

impl LightingEnvSession {
    pub(super) fn project_wave2(
        &self,
        time: Option<f32>,
        pixels: [f32; 2],
        vp: Mat4,
    ) -> Result<ProjectedLightingEnv, String> {
        let profile = self
            .interaction
            .as_ref()
            .ok_or("wave2.scene: missing profile")?;
        #[allow(unused_mut)]
        let mut events = Events::Av(profile);
        #[cfg(windows)]
        if let Some(guest) = &self.ac {
            events = Events::Ac(guest);
        } else if let Some(guest) = &self.a2r {
            events = Events::A2r(guest);
        }
        ProjectionContext {
            compiled: self.session.compiled(),
            profile,
            root: self.project_root.as_deref(),
            pixels,
            eye: self.default_eye,
            vp,
            previous: Some(&self.current),
        }
        .project(&events, time)
    }

    pub(super) fn step_wave2(
        &mut self,
        runtime: &mut SurfaceRuntime,
        input: Wave2Input<'_>,
    ) -> Result<(), String> {
        let generation = self.next_generation(runtime)?;
        let elapsed = self.elapsed + input.seconds;
        if !input.seconds.is_finite() || input.seconds < 0.0 || !elapsed.is_finite() {
            return Err("wave2.step: elapsed must be finite and nonnegative".into());
        }
        let state = self
            .wave2
            .as_ref()
            .ok_or("wave2.scene: no active Wave 2 state")?;
        let profile = self
            .interaction
            .as_ref()
            .ok_or("wave2.scene: missing profile")?;
        let life_ticks = state.life_ticks;
        let compiled = self.session.compiled();
        let projection = ProjectionContext {
            compiled,
            profile,
            root: self.project_root.as_deref(),
            pixels: self.pixels,
            eye: self.default_eye,
            vp: self.default_vp,
            previous: Some(&self.current),
        };
        if !input.physics.is_empty() && self.physics.is_none() {
            return Err("physics.world: no active physics".into());
        }
        if let Some(physics) = self.physics.as_mut() {
            physics.apply_host_poses(&self.poses.world)?;
        }
        let mut effects = self.effects.clone();
        if let Some(command) = input.effects {
            effects
                .as_mut()
                .ok_or("effects.scene: no active effects")?
                .command(command)?;
        }
        if let Some(effects) = &mut effects {
            effects.place_emitters(&self.current)?;
            effects.advance(input.seconds)?;
        }
        let eye_y_offset = self.camera_eye_y_offset;
        let fov_override = self.camera_fov_override;
        let lateral_offset = self.camera_lateral_offset;
        let roll_rad = self.camera_roll_rad;
        let tp_dist = self.camera_third_person_dist;
        let tp_offset = self.camera_third_person_offset;
        let camera_pose_override = self.camera_pose_override;
        let hide_view_space = self.poses.hide_view;
        let directional_shadow = self.directional_shadow;
        let stylized_cel_rim = self.stylized_cel_rim;
        let pmrem_ibl = self.pmrem_ibl;
        let world_weathering = self.world_weathering;
        let camera_view_fov_override = self.camera_view_fov_override;
        let primitive_triplanar_scale = self.primitive_triplanar_scale;
        let postfx_override = self.postfx_override;
        let dynamic_point_lights = &self.dynamic_point_lights;
        let surface_decals = &self.surface_decals;
        let dynamic_poses = &self.poses.world;
        let view_space_poses = &self.poses.view;
        let physics = &mut self.physics;
        let current = &self.current;
        let surface = self.surface;
        let mut operation = |writer: &mut EventWriter<'_>| {
            let events = std::cell::RefCell::new(writer);
            let physics_bursts = std::cell::RefCell::new(Vec::new());
            let dispatch = |name: &str, args: &[SceneEventArg<'_>], required| {
                projection.dispatch(&mut events.borrow_mut(), name, args, required)
            };
            let mut finish = |candidate: &mut ProjectedLightingEnv,
                              world: Option<&agp::physics3d::PhysicsWorldState>| {
                candidate.advance_camera_with_overrides(
                    current,
                    input.camera,
                    input.seconds,
                    eye_y_offset,
                    fov_override,
                )?;
                candidate.apply_fps_tactical_camera(
                    lateral_offset,
                    roll_rad,
                    tp_dist,
                    tp_offset,
                    hide_view_space,
                    |origin, dir, range| {
                        let w = world?;
                        let skip = 0.36_f32;
                        if range <= skip {
                            return None;
                        }
                        match w.raycast(origin + dir * skip, dir, range - skip, false) {
                            Ok(Some(hit)) if hit.body.name != "player" => Some(skip + hit.distance),
                            _ => None,
                        }
                    },
                );
                if let Some((eye, target)) = camera_pose_override {
                    candidate.camera.eye = eye;
                    candidate.camera.target = target;
                    candidate.camera.up = Vec3::Y;
                    candidate.view_proj = candidate.camera.view_proj();
                    candidate.frame.eye_pos = eye;
                    candidate.frame.camera_vp = Some(candidate.view_proj);
                    candidate.place_view_space();
                }
                LightingEnvSession::apply_pose_map(dynamic_poses, candidate);
                LightingEnvSession::apply_view_space_pose_map(view_space_poses, candidate);
                LightingEnvSession::apply_frame_overrides(
                    directional_shadow,
                    stylized_cel_rim,
                    pmrem_ibl,
                    world_weathering,
                    camera_view_fov_override,
                    primitive_triplanar_scale,
                    postfx_override,
                    dynamic_point_lights,
                    candidate,
                );
                if let Some(effects) = &mut effects {
                    effects.place_emitters(candidate)?;
                    if let Some(("RaycastDown", args)) = input.pointer {
                        effects.pointer_burst(args)?;
                    }
                    for event in physics_bursts.borrow().iter() {
                        effects.physics_burst(event)?;
                    }
                    effects.synchronize_with_poses(candidate, dynamic_poses, view_space_poses)?;
                }
                LightingEnvSession::apply_surface_decals(surface_decals, candidate);
                let elapsed = world.map_or(elapsed, |w| {
                    (w.tick() as f64 * f64::from(w.fixed_dt())) as f32
                });
                publish(
                    runtime, surface, candidate, &mut self.entity_layer, &self.poses, elapsed,
                )
            };
            let effects_event = input
                .effects
                .map(EffectsCommand::event_args)
                .transpose()?
                .flatten();
            let initial = || {
                let mut changed = false;
                for message in input.messages {
                    changed |= dispatch(message, &[], true)?;
                }
                if let Some((message, args)) = input.pointer {
                    changed |= dispatch(message, args, true)?;
                }
                if let Some((message, args)) = &effects_event {
                    changed |= dispatch(message, args, false)?;
                }
                Ok::<_, String>(changed)
            };
            if let Some(physics) = physics.as_mut() {
                let defer_visuals = !physics.needs_substep_projection();
                let result = physics.advance(
                    current,
                    input.seconds,
                    input.physics,
                    |time, observation| {
                        let defer = defer_visuals && matches!(&observation, PhysicsObservation::Fixed(..));
                        let changed = match observation {
                            PhysicsObservation::Before => initial()?,
                            PhysicsObservation::Fixed(fixed_events, animated) => {
                                let mut changed =
                                    (life_ticks && dispatch("Life.Tick", &[], false)?) || animated;
                                for event in fixed_events {
                                    physics_bursts.borrow_mut().push(event.clone());
                                    let first = body_ref(&event.first);
                                    let second = body_ref(&event.second);
                                    changed |= dispatch(
                                        message(event.kind).name(),
                                        &first.event_args(&second)?,
                                        false,
                                    )?;
                                }
                                changed
                            }
                            PhysicsObservation::Final => true,
                        };
                        if !changed {
                            Ok(PhysicsProjection::Keep)
                        } else if defer {
                            // Visual-only effects can read the final event state once per frame.
                            Ok(PhysicsProjection::Defer)
                        } else {
                            projection
                                .project(&events.borrow().reader(), time)
                                .map(PhysicsProjection::Replace)
                        }
                    },
                    finish,
                )?;
                Ok::<_, String>((result, physics.elapsed()))
            } else {
                let initial_changed = initial()?;
                let ticked =
                    life_ticks && input.seconds > 0.0 && dispatch("Life.Tick", &[], false)?;
                let mut candidate = if initial_changed || ticked || current.time_varying {
                    projection.project(
                        &events.borrow().reader(),
                        (elapsed > 0.0).then_some(elapsed),
                    )?
                } else {
                    current.clone()
                };
                let uploads = finish(&mut candidate, None)?;
                Ok(((candidate, uploads), elapsed))
            }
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
        let ((candidate, uploads), elapsed) = result?;
        self.current = candidate;
        self.effects = effects;
        self.elapsed = elapsed;
        self.generation = generation;
        self.mesh_uploads += uploads;
        Ok(())
    }

    pub(super) fn reset_wave2(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        let compiled = self.session.compiled();
        let root = self.project_root.as_deref();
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
        let (state, physics, effects) = initialize(
            &self.session,
            Some(&profile),
            &mut current,
            root,
            self.wave2.as_ref().is_some_and(|state| state.life_ticks),
            None,
        )?;
        if native
            && self
                .effects
                .as_ref()
                .map(EffectsScene::emitter_texture_digests)
                != effects.as_ref().map(EffectsScene::emitter_texture_digests)
        {
            return Err("wave2.texture-receipt: emitter assets changed since mount".into());
        }
        let uploads = publish(
            runtime, self.surface, &current, &mut self.entity_layer, &self.poses, 0.0,
        )?;
        self.current = current;
        self.interaction = Some(profile);
        self.wave2 = state;
        self.physics = physics;
        self.effects = effects;
        self.elapsed = 0.0;
        self.generation = next;
        self.mesh_uploads += uploads;
        #[cfg(windows)]
        {
            self.ac = ac;
            self.a2r = a2r;
        }
        self.reapply_vehicle_handling()?;
        Ok(())
    }
}
