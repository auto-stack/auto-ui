//! Resident W3-3 state: 3D NavMesh + A* agent steering, Two-Bone/CCD IK chains,
//! keyframe + morph target rigs, physical transmission surfaces, and SSAO/DOF PostFX.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use ace_av::age_package::{
    project_advanced_sim, AdvancedSimCommand, ExecLimits, IkSolverKind as AvIkSolver,
    InteractionEventSession, KeyframePreset as AvKeyframePreset, NavMeshPreset as AvNavPreset,
    ObservedAdvancedSim,
};
use ace_core::source::age_package::AgePackageCompilation;
use ace_core::source::age_resources::CAP_AGE3D_ADVANCED_SIM_RENDER;
use agp::assets::ModelData;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::procedural::{generate_primitive, PrimitiveKind, PrimitiveSpec};
use agp::render3d::{
    IkChainSpec, IkChainState, IkChainStats, IkSolverKind, KeyframePreset, KeyframeRigSpec,
    KeyframeRigState, KeyframeRigStats, NavAgentSpec, NavAgentState, NavAgentStats, NavMeshGrid,
    NavMeshPreset, NavMeshSpec, NavObstacleSpec, PostFxDef, TransmissionSpec,
};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::Serialize;

use super::compute_shader::ComputeShaderState;
use super::{
    join, project_interaction, publish, AgeSession, InteractionProfile, LightingEnvSession,
    PreparedLightingEnv, ProjectedLightingEnv,
};

type Dispatch<'a> = dyn FnOnce(&InteractionEventSession, &ExecLimits) -> Result<(), String> + 'a;

#[derive(Clone)]
struct IkEntry {
    state: IkChainState,
    follow_agent: Option<String>,
    orbit_speed: f32,
    base_target: [f32; 3],
}

#[derive(Clone)]
struct TransmissionEntry {
    spec: TransmissionSpec,
    model: Arc<ModelData>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NavAgentWitness {
    pub walkable_cells: usize,
    pub blocked_cells: usize,
    pub path_waypoints: usize,
    pub path_length: f32,
    pub agent_pos: [f32; 3],
    pub reached: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IkWitness {
    pub solver: &'static str,
    pub joint_count: usize,
    pub effector_pos: [f32; 3],
    pub target_pos: [f32; 3],
    pub effector_error: f32,
    pub iterations: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KeyframeWitness {
    pub preset: &'static str,
    pub clip_time: f32,
    pub morph_weight: f32,
    pub part_count: usize,
    pub vertex_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TransmissionWitness {
    pub ior: f32,
    pub transmission: f32,
    pub thickness: f32,
    pub roughness: f32,
    pub dispersion: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PostFxAdvWitness {
    pub ssao_enabled: bool,
    pub ssao_intensity: f32,
    pub dof_enabled: bool,
    pub dof_focus_distance: f32,
    pub dof_bokeh_radius: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AdvancedSimWitness {
    pub profile: &'static str,
    pub elapsed: f32,
    pub nav_agents: BTreeMap<String, NavAgentWitness>,
    pub ik_chains: BTreeMap<String, IkWitness>,
    pub keyframe_rigs: BTreeMap<String, KeyframeWitness>,
    pub transmissions: BTreeMap<String, TransmissionWitness>,
    pub postfx_advanced: Option<PostFxAdvWitness>,
}

#[derive(Clone)]
pub(super) struct AdvancedSimState {
    navmeshes: BTreeMap<String, NavMeshGrid>,
    nav_agents: BTreeMap<String, NavAgentState>,
    ik_chains: BTreeMap<String, IkEntry>,
    keyframe_rigs: BTreeMap<String, KeyframeRigState>,
    transmissions: BTreeMap<String, TransmissionEntry>,
    postfx_adv: Option<(String, PostFxAdvWitness, f32, f32)>, // (id, summary, ssao_radius, dof_range)
    compute_shader: Option<ComputeShaderState>,
}

impl AdvancedSimState {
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
        let observed = project_advanced_sim(&compiled.description, component)
            .unwrap_or_else(ObservedAdvancedSim::default);

        let mut navmeshes = BTreeMap::new();
        for (id, cfg) in observed.navmeshes {
            let grid = NavMeshGrid::build(&NavMeshSpec {
                width: cfg.width,
                depth: cfg.depth,
                cell_size: cfg.cell_size,
                agent_radius: cfg.agent_radius,
                preset: match cfg.preset {
                    AvNavPreset::Arena => NavMeshPreset::Arena,
                    AvNavPreset::Maze => NavMeshPreset::Maze,
                    AvNavPreset::Courtyard => NavMeshPreset::Courtyard,
                    AvNavPreset::Custom => NavMeshPreset::Custom,
                },
                custom_obstacles: cfg
                    .obstacles
                    .into_iter()
                    .map(|[cx, cy, cz, hx, hy, hz]| NavObstacleSpec {
                        center: [cx, cy, cz],
                        half_extents: [hx, hy, hz],
                    })
                    .collect(),
                seed: cfg.seed,
            })
            .map_err(|e| e.to_string())?;
            navmeshes.insert(id, grid);
        }

        let mut nav_agents = BTreeMap::new();
        for (id, cfg) in observed.nav_agents {
            let grid = navmeshes
                .get(&cfg.navmesh)
                .ok_or_else(|| format!("navAgent3d `{id}` references unknown navMesh3d `{}`", cfg.navmesh))?;
            let state = NavAgentState::new(
                cfg.navmesh,
                &NavAgentSpec {
                    start: cfg.start,
                    goal: cfg.goal,
                    speed: cfg.speed,
                    radius: cfg.radius,
                    color: cfg.color,
                },
                grid,
            )
            .map_err(|e| e.to_string())?;
            nav_agents.insert(id, state);
        }

        let mut ik_chains = BTreeMap::new();
        for (id, cfg) in observed.ik_chains {
            let state = IkChainState::new(IkChainSpec {
                solver: match cfg.solver {
                    AvIkSolver::TwoBone => IkSolverKind::TwoBone,
                    AvIkSolver::Ccd => IkSolverKind::Ccd,
                },
                root: cfg.root,
                target: cfg.target,
                pole: cfg.pole,
                lengths: cfg.lengths,
                max_iterations: cfg.max_iterations,
                tolerance: cfg.tolerance,
                color: cfg.color,
            })
            .map_err(|e| e.to_string())?;
            ik_chains.insert(
                id,
                IkEntry {
                    base_target: cfg.target,
                    follow_agent: cfg.follow_agent,
                    orbit_speed: cfg.orbit_speed,
                    state,
                },
            );
        }

        let mut keyframe_rigs = BTreeMap::new();
        for (id, cfg) in observed.keyframe_rigs {
            let rig = KeyframeRigState::new(KeyframeRigSpec {
                preset: match cfg.preset {
                    AvKeyframePreset::Clockwork => KeyframePreset::Clockwork,
                    AvKeyframePreset::Diorama => KeyframePreset::Diorama,
                    AvKeyframePreset::Crystal => KeyframePreset::Crystal,
                },
                position: cfg.position,
                scale: cfg.scale,
                duration: cfg.duration,
                speed: cfg.speed,
                morph_weight: cfg.morph_weight,
                playing: cfg.playing,
            })
            .map_err(|e| e.to_string())?;
            keyframe_rigs.insert(id, rig);
        }

        let mut transmissions = BTreeMap::new();
        for (id, cfg) in observed.transmissions {
            let prim = match cfg.kind.as_str() {
                "box" => PrimitiveKind::default_box(),
                "sphere" => PrimitiveKind::default_sphere(),
                "cylinder" => PrimitiveKind::default_cylinder(),
                "cone" => PrimitiveKind::default_cone(),
                "capsule" => PrimitiveKind::default_capsule(),
                "plane" => PrimitiveKind::default_plane(),
                "torus" => PrimitiveKind::default_torus(),
                other => return Err(format!("transmissionMaterial3d `{id}` unsupported kind `{other}`")),
            };
            let model = Arc::new(generate_primitive(&PrimitiveSpec::new(prim)).map_err(|e| e.to_string())?);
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
            transmissions.insert(
                id.clone(),
                TransmissionEntry {
                    spec: TransmissionSpec {
                        id,
                        mesh: mesh_key,
                        model: transform,
                        ior: cfg.ior,
                        transmission: cfg.transmission,
                        thickness: cfg.thickness,
                        roughness: cfg.roughness,
                        dispersion: cfg.dispersion,
                        attenuation_color: cfg.attenuation_color,
                        color: cfg.color,
                        double_sided: cfg.double_sided,
                    },
                    model,
                },
            );
        }

        let postfx_adv = observed.postfx_advanced.into_iter().next().map(|(id, cfg)| {
            (
                id,
                PostFxAdvWitness {
                    ssao_enabled: cfg.ssao_enabled,
                    ssao_intensity: cfg.ssao_intensity,
                    dof_enabled: cfg.dof_enabled,
                    dof_focus_distance: cfg.dof_focus_distance,
                    dof_bokeh_radius: cfg.dof_bokeh_radius,
                },
                cfg.ssao_radius,
                cfg.dof_focus_range,
            )
        });

        let compute_shader = include_nested
            .then(|| ComputeShaderState::from_compiled(compiled, component).ok())
            .flatten();

        Ok(Self {
            navmeshes,
            nav_agents,
            ik_chains,
            keyframe_rigs,
            transmissions,
            postfx_adv,
            compute_shader,
        })
    }

    pub(super) fn synchronize(
        &mut self,
        projected: &mut ProjectedLightingEnv,
        elapsed: f32,
        dt: f32,
        pixels: [f32; 2],
    ) -> Result<(), String> {
        if let Some(cs) = &mut self.compute_shader {
            cs.synchronize(projected, elapsed, dt, pixels)?;
        }

        for agent in self.nav_agents.values_mut() {
            agent.step(dt);
        }

        // Snapshot agent positions before mutating IK targets
        let agent_positions: BTreeMap<String, Vec3> = self
            .nav_agents
            .iter()
            .map(|(k, a)| (k.clone(), a.pos))
            .collect();

        for ik in self.ik_chains.values_mut() {
            if let Some(agent_id) = &ik.follow_agent {
                if let Some(&apos) = agent_positions.get(agent_id) {
                    ik.state.spec.target = [apos.x, ik.base_target[1].max(0.4), apos.z];
                }
            } else if ik.orbit_speed.abs() > 1e-6 {
                let a = elapsed * ik.orbit_speed;
                ik.state.spec.target = [
                    ik.base_target[0] + a.cos() * 0.85,
                    ik.base_target[1] + (a * 1.3).sin() * 0.45,
                    ik.base_target[2] + a.sin() * 0.85,
                ];
            }
            ik.state.solve();
        }

        let mut extra_batches = Vec::new();
        for grid in self.navmeshes.values() {
            for (k, m) in grid.model_uploads() {
                projected.models.entry(k).or_insert_with(|| (Arc::clone(m), 0, false));
            }
            extra_batches.extend(grid.render_batches().map_err(|e| e.to_string())?);
        }
        for agent in self.nav_agents.values() {
            let (k, m) = agent.model_upload();
            projected.models.entry(k).or_insert_with(|| (Arc::clone(m), 0, false));
            extra_batches.push(agent.render_batch().map_err(|e| e.to_string())?);
        }
        for ik in self.ik_chains.values() {
            for (k, m) in ik.state.model_uploads() {
                projected.models.entry(k).or_insert_with(|| (Arc::clone(m), 0, false));
            }
            extra_batches.extend(ik.state.render_batches().map_err(|e| e.to_string())?);
        }
        for rig in self.keyframe_rigs.values_mut() {
            rig.rebuild_morph(elapsed);
            for (k, m) in rig.model_uploads() {
                projected.models.entry(k).or_insert_with(|| (Arc::clone(m), 0, false));
            }
            extra_batches.extend(rig.render_batches(elapsed).map_err(|e| e.to_string())?);
        }

        if !extra_batches.is_empty() {
            let start = projected
                .advanced_sim_batch_start
                .unwrap_or(projected.frame.batches.len());
            projected
                .frame
                .replace_batch_suffix(start, extra_batches)
                .map_err(|e| e.to_string())?;
            projected.advanced_sim_batch_start = Some(start);
        }

        let mut tr_specs = Vec::with_capacity(self.transmissions.len());
        for entry in self.transmissions.values() {
            projected
                .models
                .entry(entry.spec.mesh.clone())
                .or_insert_with(|| (Arc::clone(&entry.model), 0, false));
            tr_specs.push(entry.spec.clone());
        }
        projected.frame.set_transmission(tr_specs);

        if let Some((_, ref adv, ssao_r, dof_r)) = self.postfx_adv {
            let base = projected
                .frame
                .postfx
                .unwrap_or_else(PostFxDef::passthrough);
            projected.frame.postfx = Some(
                base.with_ssao_dof(
                    adv.ssao_enabled,
                    ssao_r,
                    adv.ssao_intensity,
                    adv.dof_enabled,
                    adv.dof_focus_distance,
                    dof_r,
                    adv.dof_bokeh_radius,
                )
                .map_err(|e| e.to_string())?,
            );
        }

        Ok(())
    }

    pub(super) fn command(&mut self, command: &AdvancedSimCommand) -> Result<(), String> {
        match command {
            AdvancedSimCommand::SetNavGoal { id, goal } => {
                let agent = self
                    .nav_agents
                    .get_mut(id)
                    .ok_or_else(|| format!("navAgent3d `{id}` not found"))?;
                let grid = self
                    .navmeshes
                    .get(&agent.navmesh_id)
                    .ok_or_else(|| format!("navMesh3d `{}` not found", agent.navmesh_id))?;
                agent.set_goal(*goal, grid);
                Ok(())
            }
            AdvancedSimCommand::SetIkTarget { id, target } => {
                let ik = self
                    .ik_chains
                    .get_mut(id)
                    .ok_or_else(|| format!("ikChain3d `{id}` not found"))?;
                ik.follow_agent = None;
                ik.orbit_speed = 0.0;
                ik.base_target = *target;
                ik.state.spec.target = *target;
                ik.state.solve();
                Ok(())
            }
            AdvancedSimCommand::SetTransmissionParams {
                id,
                ior,
                transmission,
                thickness,
                roughness,
                dispersion,
            } => {
                let entry = self
                    .transmissions
                    .get_mut(id)
                    .ok_or_else(|| format!("transmissionMaterial3d `{id}` not found"))?;
                entry.spec.ior = *ior;
                entry.spec.transmission = *transmission;
                entry.spec.thickness = *thickness;
                entry.spec.roughness = *roughness;
                entry.spec.dispersion = *dispersion;
                entry.spec.validate().map_err(|e| e.to_string())
            }
            AdvancedSimCommand::SetPostFxAdvanced {
                id,
                ssao_enabled,
                ssao_intensity,
                dof_enabled,
                dof_focus_distance,
                dof_focus_range,
                dof_bokeh_radius,
            } => {
                let slot = self
                    .postfx_adv
                    .as_mut()
                    .filter(|(pid, _, _, _)| pid == id)
                    .ok_or_else(|| format!("postfxAdvanced3d `{id}` not found"))?;
                slot.1.ssao_enabled = *ssao_enabled;
                slot.1.ssao_intensity = *ssao_intensity;
                slot.1.dof_enabled = *dof_enabled;
                slot.1.dof_focus_distance = *dof_focus_distance;
                slot.1.dof_bokeh_radius = *dof_bokeh_radius;
                slot.3 = *dof_focus_range;
                Ok(())
            }
            AdvancedSimCommand::SetKeyframeMorph { id, morph_weight } => {
                let rig = self
                    .keyframe_rigs
                    .get_mut(id)
                    .ok_or_else(|| format!("keyframeRig3d `{id}` not found"))?;
                rig.spec.morph_weight = morph_weight.clamp(0.0, 1.0);
                rig.spec.playing = false;
                Ok(())
            }
        }
    }

    pub(super) fn witness(&self, elapsed: f32) -> AdvancedSimWitness {
        let nav_agents = self
            .nav_agents
            .iter()
            .filter_map(|(k, a)| {
                self.navmeshes.get(&a.navmesh_id).map(|g| {
                    let s: NavAgentStats = a.stats(g);
                    (
                        k.clone(),
                        NavAgentWitness {
                            walkable_cells: s.walkable_cells,
                            blocked_cells: s.blocked_cells,
                            path_waypoints: s.path_waypoints,
                            path_length: s.path_length,
                            agent_pos: s.agent_pos,
                            reached: s.reached,
                        },
                    )
                })
            })
            .collect();
        let ik_chains = self
            .ik_chains
            .iter()
            .map(|(k, entry)| {
                let s: IkChainStats = entry.state.stats();
                (
                    k.clone(),
                    IkWitness {
                        solver: s.solver,
                        joint_count: s.joint_count,
                        effector_pos: s.effector_pos,
                        target_pos: s.target_pos,
                        effector_error: s.effector_error,
                        iterations: s.iterations,
                    },
                )
            })
            .collect();
        let keyframe_rigs = self
            .keyframe_rigs
            .iter()
            .map(|(k, rig)| {
                let s: KeyframeRigStats = rig.stats(elapsed);
                (
                    k.clone(),
                    KeyframeWitness {
                        preset: s.preset,
                        clip_time: s.clip_time,
                        morph_weight: s.morph_weight,
                        part_count: s.part_count,
                        vertex_count: s.vertex_count,
                    },
                )
            })
            .collect();
        let transmissions = self
            .transmissions
            .iter()
            .map(|(k, t)| {
                (
                    k.clone(),
                    TransmissionWitness {
                        ior: t.spec.ior,
                        transmission: t.spec.transmission,
                        thickness: t.spec.thickness,
                        roughness: t.spec.roughness,
                        dispersion: t.spec.dispersion,
                    },
                )
            })
            .collect();
        AdvancedSimWitness {
            profile: CAP_AGE3D_ADVANCED_SIM_RENDER,
            elapsed,
            nav_agents,
            ik_chains,
            keyframe_rigs,
            transmissions,
            postfx_advanced: self.postfx_adv.as_ref().map(|(_, w, _, _)| w.clone()),
        }
    }
}

impl LightingEnvSession {
    pub fn mount_advanced_sim(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        project_root: PathBuf,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let session = AgeSession::open_advanced_sim_modules(modules, entry).map_err(join)?;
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
        let mut adv = AdvancedSimState::from_compiled(session.compiled(), interaction.component)?;
        adv.synchronize(&mut current, 0.0, 0.0, pixels)?;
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
        mounted.advanced_sim = Some(adv);
        Ok(mounted)
    }

    pub fn has_advanced_sim(&self) -> bool {
        self.advanced_sim.is_some()
    }

    pub fn advanced_sim_witness(&self) -> Result<AdvancedSimWitness, String> {
        if let Some(w3) = &self.wave3 {
            return Ok(w3.advanced_sim.witness(self.elapsed));
        }
        self.advanced_sim
            .as_ref()
            .ok_or_else(|| "advanced_sim: no active W3-3 state".to_owned())
            .map(|adv| adv.witness(self.elapsed))
    }

    pub fn advanced_sim_command(
        &mut self,
        runtime: &mut SurfaceRuntime,
        command: &AdvancedSimCommand,
    ) -> Result<(), String> {
        if self.wave3.is_some() {
            return self.step_wave3(
                runtime,
                0.0,
                CameraControlInput::default(),
                Some(super::Wave3Command::AdvancedSim(command)),
                &[],
                None,
            );
        }
        self.step_advanced_sim(runtime, 0.0, CameraControlInput::default(), Some(command), None)
    }

    pub(super) fn reset_advanced_sim(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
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
        let mut adv = AdvancedSimState::from_compiled(compiled, profile.component)?;
        adv.synchronize(&mut candidate, 0.0, 0.0, self.pixels)?;
        let uploads = publish(
            runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, 0.0,
        )?;
        runtime.frame(None, &Default::default()).map_err(|e| e.to_string())?;
        self.current = candidate;
        self.interaction = Some(profile);
        self.advanced_sim = Some(adv);
        self.generation = next;
        self.mesh_uploads += uploads;
        self.elapsed = 0.0;
        Ok(())
    }

    pub(super) fn step_advanced_sim(
        &mut self,
        runtime: &mut SurfaceRuntime,
        seconds: f32,
        input: CameraControlInput,
        command: Option<&AdvancedSimCommand>,
        dispatch: Option<Box<Dispatch<'_>>>,
    ) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        let elapsed = self.elapsed + seconds;
        if !seconds.is_finite() || seconds < 0.0 || !elapsed.is_finite() {
            return Err("advanced_sim.step: elapsed must be finite and nonnegative".into());
        }
        let profile = self
            .interaction
            .as_ref()
            .ok_or("advanced_sim: missing interaction profile")?;
        let mut adv = self
            .advanced_sim
            .clone()
            .ok_or("advanced_sim: no active W3-3 state")?;
        if let Some(command) = command {
            adv.command(command)?;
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
            adv.synchronize(&mut candidate, elapsed, seconds, self.pixels)?;
            let uploads = publish(
                runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, elapsed,
            )?;
            Ok((candidate, uploads))
        };
        let (candidate, uploads) = match &profile.events {
            Some(events) => events.transaction(&limits, operation),
            None => operation(),
        }?;
        self.current = candidate;
        self.advanced_sim = Some(adv);
        self.elapsed = elapsed;
        self.generation = next;
        self.mesh_uploads += uploads;
        Ok(())
    }
}
