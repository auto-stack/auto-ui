use ace_av::age_package::{EffectsCommand, PhysicsCommand};
use ace_core::source::age_package::{w2::SceneEventArg, AgeSceneElement};
use ace_core::source::age_resources::{CAP_AGE3D_PARTICLES_SKINNING, CAP_AGE3D_RAPIER_PHYSICS};

use super::physics::{body_ref, message, PhysicsObservation};
use super::*;

#[cfg(windows)]
pub enum Wave2Module<'a> {
    Ac { directory: &'a Path, prebuilt: bool },
    A2r { directory: &'a Path, prebuilt: bool },
}

#[derive(Default)]
pub(super) struct SessionState {
    #[cfg(windows)]
    accepted: Vec<OwnedCall>,
    #[cfg(windows)]
    restore_error: Option<String>,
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
    let effects = projected
        .effect_projection
        .is_some()
        .then(|| EffectsScene::from_projected(projected, root))
        .transpose()?;
    Ok((Some(SessionState::default()), physics, effects))
}

struct ProjectionContext<'a> {
    compiled: &'a AgePackageCompilation,
    profile: &'a InteractionProfile,
    root: Option<&'a Path>,
    pixels: [f32; 2],
    eye: Vec3,
    vp: Mat4,
    previous: Option<&'a ProjectedLightingEnv>,
}

impl ProjectionContext<'_> {
    #[cfg(windows)]
    fn native(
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

    fn project(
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

    fn dispatch(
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

enum Events<'a> {
    Av(&'a InteractionProfile),
    #[cfg(windows)]
    Ac(&'a AcAssetGuest),
    #[cfg(windows)]
    A2r(&'a A2rAssetGuest),
}

enum EventWriter<'a> {
    Av(&'a InteractionProfile),
    #[cfg(windows)]
    Ac(&'a mut AcAssetGuest),
    #[cfg(windows)]
    A2r(&'a mut A2rAssetGuest),
}

impl EventWriter<'_> {
    fn reader(&self) -> Events<'_> {
        match self {
            Self::Av(profile) => Events::Av(profile),
            #[cfg(windows)]
            Self::Ac(guest) => Events::Ac(guest),
            #[cfg(windows)]
            Self::A2r(guest) => Events::A2r(guest),
        }
    }

    fn dispatch(&mut self, message: &str, args: &[SceneEventArg<'_>]) -> Result<(), String> {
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

#[cfg(windows)]
struct OwnedCall {
    message: String,
    args: Vec<OwnedArg>,
}

#[cfg(windows)]
enum OwnedArg {
    Bool(bool),
    Int(i32),
    Float(f32),
    Text(String),
}

#[cfg(windows)]
impl OwnedCall {
    fn new(message: &str, args: &[SceneEventArg<'_>]) -> Self {
        Self {
            message: message.into(),
            args: args
                .iter()
                .map(|arg| match *arg {
                    SceneEventArg::Bool(value) => OwnedArg::Bool(value),
                    SceneEventArg::Int(value) => OwnedArg::Int(value),
                    SceneEventArg::Float(value) => OwnedArg::Float(value),
                    SceneEventArg::Text(value) => OwnedArg::Text(value.into()),
                })
                .collect(),
        }
    }

    fn replay(&self, events: &mut EventWriter<'_>) -> Result<(), String> {
        let args: Vec<_> = self
            .args
            .iter()
            .map(|arg| match arg {
                OwnedArg::Bool(value) => SceneEventArg::Bool(*value),
                OwnedArg::Int(value) => SceneEventArg::Int(*value),
                OwnedArg::Float(value) => SceneEventArg::Float(*value),
                OwnedArg::Text(value) => SceneEventArg::Text(value),
            })
            .collect();
        events.dispatch(&self.message, &args)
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
        let (directory, prebuilt) = match &module {
            Wave2Module::Ac {
                directory,
                prebuilt,
            }
            | Wave2Module::A2r {
                directory,
                prebuilt,
            } => (*directory, *prebuilt),
        };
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
        let (ac, a2r, current) = match module {
            Wave2Module::Ac {
                directory,
                prebuilt,
            } => {
                let module = if prebuilt {
                    AcAssetModule::load_with_profile(
                        modules.to_vec(),
                        entry,
                        directory,
                        asset_profile,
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
        Ok(Self {
            session,
            ac,
            a2r,
            project_root: Some(project_root),
            current,
            interaction: Some(profile),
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
        #[cfg(windows)]
        let state = self
            .wave2
            .as_mut()
            .ok_or("wave2.scene: no active Wave 2 state")?;
        #[cfg(windows)]
        if let Some(error) = &state.restore_error {
            return Err(error.clone());
        }
        let profile = self
            .interaction
            .as_ref()
            .ok_or("wave2.scene: missing profile")?;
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
        let mut effects = self.effects.clone();
        if let Some(command) = input.effects {
            effects
                .as_mut()
                .ok_or("effects.scene: no active effects")?
                .command(command)?;
        }
        if let Some(effects) = &mut effects {
            effects.advance(input.seconds)?;
        }
        #[cfg(windows)]
        let staged = std::cell::RefCell::new(Vec::new());
        let mut events = EventWriter::Av(profile);
        #[cfg(windows)]
        if let Some(guest) = &mut self.ac {
            events = EventWriter::Ac(guest);
        } else if let Some(guest) = &mut self.a2r {
            events = EventWriter::A2r(guest);
        }
        let mut operation = || {
            let events = std::cell::RefCell::new(&mut events);
            let dispatch = |name: &str, args: &[SceneEventArg<'_>], required| {
                #[cfg(windows)]
                if !matches!(&**events.borrow(), EventWriter::Av(_)) {
                    if compiled.description.components[profile.component]
                        .handler_msgs
                        .iter()
                        .any(|msg| msg == name)
                    {
                        staged.borrow_mut().push(OwnedCall::new(name, args));
                    }
                }
                projection.dispatch(&mut events.borrow_mut(), name, args, required)
            };
            let mut finish = |candidate: &mut ProjectedLightingEnv| {
                if let Some(effects) = &effects {
                    effects.synchronize(candidate)?;
                }
                candidate.advance_camera(&self.current, input.camera, input.seconds)?;
                publish(runtime, self.surface, candidate)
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
            if let Some(physics) = &mut self.physics {
                let result = physics.advance(
                    &self.current,
                    input.seconds,
                    input.physics,
                    |time, observation| {
                        let changed = match observation {
                            PhysicsObservation::Before => initial()?,
                            PhysicsObservation::Fixed(fixed_events, animated) => {
                                let mut changed = dispatch("Life.Tick", &[], false)? || animated;
                                for event in fixed_events {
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
                        if changed {
                            projection
                                .project(&events.borrow().reader(), time)
                                .map(Some)
                        } else {
                            Ok(None)
                        }
                    },
                    finish,
                )?;
                Ok::<_, String>((result, physics.elapsed()))
            } else {
                let initial_changed = initial()?;
                let ticked = input.seconds > 0.0 && dispatch("Life.Tick", &[], false)?;
                let mut candidate = if initial_changed || ticked || self.current.time_varying {
                    projection.project(
                        &events.borrow().reader(),
                        (elapsed > 0.0).then_some(elapsed),
                    )?
                } else {
                    self.current.clone()
                };
                let uploads = finish(&mut candidate)?;
                Ok(((candidate, uploads), elapsed))
            }
        };
        let result = match profile.events.as_ref() {
            Some(av) => av.transaction(&ExecLimits::default(), operation),
            None => operation(),
        };
        #[cfg(windows)]
        if result.is_err() && !staged.borrow().is_empty() {
            let root = self.project_root.as_deref().unwrap_or(Path::new("."));
            let restored = (|| {
                if let Some(guest) = &mut self.ac {
                    let mut clean = guest
                        .reopen(root, &compiled.description)
                        .map_err(|e| e.to_string())?;
                    for call in &state.accepted {
                        call.replay(&mut EventWriter::Ac(&mut clean))?;
                    }
                    *guest = clean;
                } else if let Some(guest) = &mut self.a2r {
                    let mut clean = guest.reopen(root)?;
                    for call in &state.accepted {
                        call.replay(&mut EventWriter::A2r(&mut clean))?;
                    }
                    *guest = clean;
                }
                Ok::<_, String>(())
            })();
            if let Err(error) = restored {
                let failure = format!("wave2.restore: {error}");
                state.restore_error = Some(failure.clone());
                return Err(failure);
            }
        }
        let ((candidate, uploads), elapsed) = result?;
        #[cfg(windows)]
        state.accepted.extend(staged.into_inner());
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
        let (state, physics, effects) =
            initialize(&self.session, Some(&profile), &mut current, root)?;
        let uploads = publish(runtime, self.surface, &current)?;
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
        Ok(())
    }
}
