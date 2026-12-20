//! AGE physics admission, event dispatch, and synchronization for offscreen and live scenes.

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;

use ace_av::age_package::{
    project_physics3d, ColliderGeometry, ExecLimits, InteractionEventSession, PhysicsBodyRef,
    PhysicsCommand, PhysicsMessage, RigidBodyMode,
};
use ace_core::source::age_package::{AgePackageCompilation, AgeSceneValue};
use ace_core::source::age_resources::CAP_AGE3D_RAPIER_PHYSICS;
use agp::core::scene::Transform;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::physics3d::{
    BodyId, BodyKind, BodySpec, CharacterSpec, ColliderShape, ColliderSpec, PhysicsError,
    PhysicsEvent, PhysicsEventKind, PhysicsHit, PhysicsWorldState, SweepShape,
    VehicleSpec, WheelSpec, WorldConfig,
};
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::physics_sync::PhysicsRenderBinding;
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::Serialize;

use super::{
    join, project_interaction, publish, AgeSession, InteractionProfile, LightingEnvSession,
    PreparedLightingEnv, ProjectedLightingEnv,
};

const EVENT_HISTORY_LIMIT: usize = 4_096;
type Dispatch<'a> = dyn FnOnce(&InteractionEventSession, &ExecLimits) -> Result<(), String> + 'a;

#[derive(Clone)]
pub(super) struct VisualRow {
    poses: Vec<Mat4>,
    pub(super) parts: Vec<(usize, Mat4)>,
    pub(super) instanced: bool,
}

impl VisualRow {
    pub(super) fn single(pose: Mat4, parts: Vec<(usize, Mat4)>) -> Self {
        Self {
            poses: vec![pose],
            parts,
            instanced: false,
        }
    }

    pub(super) fn instanced(batch: usize, poses: Vec<Mat4>) -> Self {
        Self {
            poses,
            parts: vec![(batch, Mat4::IDENTITY)],
            instanced: true,
        }
    }

    pub(super) fn origin(&self) -> Option<Vec3> {
        self.poses.first().map(|pose| pose.w_axis.truncate())
    }

    pub(super) fn mounted_pose(&self, projected: &ProjectedLightingEnv) -> Option<Mat4> {
        let (index, relative) = self.parts.first()?;
        let item = projected.frame.batches.get(*index)?.items.first()?;
        Some(item.model * relative.inverse())
    }
}

struct WheelBinding {
    parts: Vec<(usize, Mat4)>,
    mesh_rotation: Quat,
    mesh_scale: Vec3,
}

struct VehicleBinding {
    chassis: BodyId,
    wheels: [WheelBinding; 4],
}

struct AuthoredBinding {
    body: BodyId,
    visual: String,
    item: usize,
    pose: Mat4,
}

pub(super) struct PhysicsScene {
    world: PhysicsWorldState,
    seed: i32,
    body_order: Vec<BodyId>,
    body_by_visual: BTreeMap<String, BodyId>,
    bodies: Vec<PhysicsRenderBinding>,
    authored: Vec<AuthoredBinding>,
    authored_poses_can_change: bool,
    characters: BTreeMap<String, BodyId>,
    vehicles: BTreeMap<String, VehicleBinding>,
    trigger_velocities: BTreeMap<String, Vec3>,
    events: VecDeque<EventWitness>,
    total_events: u64,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct PhysicsInput {
    pub forward: f32,
    pub strafe: f32,
    pub jump: bool,
    pub brake: bool,
    pub handbrake: bool,
    pub boost: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VehicleTelemetry {
    pub speed: f32,
    pub lateral_speed: f32,
    pub drift_ratio: f32,
    pub grounded_wheels: u8,
    pub position: Vec3,
    pub yaw: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PhysicsWitness {
    pub profile: &'static str,
    pub seed: i32,
    pub tick: u64,
    pub body_count: usize,
    pub collider_count: usize,
    pub bodies: Vec<BodyWitness>,
    pub characters: BTreeMap<String, CharacterWitness>,
    pub vehicles: BTreeMap<String, VehicleWitness>,
    pub total_events: u64,
    pub events: Vec<EventWitness>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BodyWitness {
    pub body: PhysicsBodyRef,
    #[serde(flatten)]
    pub pose: PoseWitness,
    pub velocity: [f32; 3],
    pub sleeping: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PoseWitness {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CharacterWitness {
    pub body: PhysicsBodyRef,
    pub grounded: bool,
    pub sliding: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VehicleWitness {
    pub chassis: PhysicsBodyRef,
    pub speed: f32,
    pub wheels: [WheelWitness; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WheelWitness {
    #[serde(flatten)]
    pub pose: PoseWitness,
    pub grounded: bool,
    pub suspension_length: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EventWitness {
    pub tick: u64,
    pub kind: &'static str,
    pub first: PhysicsBodyRef,
    pub second: PhysicsBodyRef,
}

impl PhysicsScene {
    pub(super) fn from_projected(
        compiled: &AgePackageCompilation,
        component: usize,
        projected: &mut ProjectedLightingEnv,
    ) -> Result<Self, String> {
        let scene = project_physics3d(&compiled.description, component)
            .ok_or("physics.world: missing checked physicsWorld3d")?;
        let mut body_specs = Vec::new();
        let mut colliders = Vec::new();
        let mut bodies = Vec::new();
        let mut body_by_visual = BTreeMap::new();
        let mut authored = Vec::new();
        let mut body_ranges = BTreeMap::new();
        let mut trigger_velocities = BTreeMap::new();
        for (name, config) in &scene.bodies {
            if config.trigger_velocity != [0.0; 3] {
                trigger_velocities.insert(name.clone(), Vec3::from_array(config.trigger_velocity));
            }
            let visual = visual(projected, &config.target_node)?;
            if visual.poses.len() > 4_096 - body_specs.len() {
                return Err("physics.budget: too many rigid bodies".into());
            }
            body_ranges.insert(
                name.as_str(),
                body_specs.len()..body_specs.len() + visual.poses.len(),
            );
            for (index, &matrix) in visual.poses.iter().enumerate() {
                let id = BodyId {
                    name: name.clone(),
                    instance: visual.instanced.then_some(index as u32),
                };
                let kind = match config.mode {
                    RigidBodyMode::Fixed => BodyKind::Fixed,
                    RigidBodyMode::Dynamic => BodyKind::Dynamic,
                    RigidBodyMode::Kinematic => BodyKind::Kinematic,
                };
                let transform = decompose(matrix)?;
                if kind != BodyKind::Dynamic {
                    authored.push(AuthoredBinding {
                        body: id.clone(),
                        visual: config.target_node.clone(),
                        item: index,
                        pose: matrix,
                    });
                }
                body_specs.push(BodySpec {
                    id: id.clone(),
                    kind,
                    transform,
                    linear_velocity: Vec3::from_array(config.linear_velocity),
                    linear_damping: config.linear_damping,
                    angular_damping: config.angular_damping,
                    ccd_enabled: config.ccd_enabled,
                });
                if !visual.instanced {
                    body_by_visual.insert(config.target_node.clone(), id.clone());
                }
                for &(batch, local) in &visual.parts {
                    bodies.push(PhysicsRenderBinding {
                        body: id.clone(),
                        batch,
                        item: index,
                        body_from_mesh: local,
                    });
                }
            }
        }
        for config in &scene.colliders {
            let range = body_ranges
                .get(config.body.as_str())
                .ok_or("physics.collider: body is missing")?;
            if range.len() > 8_192 - colliders.len() {
                return Err("physics.budget: too many colliders".into());
            }
            let shape = match &config.geometry {
                ColliderGeometry::Box(extents) => ColliderShape::Box {
                    half_extents: Vec3::from_array(*extents),
                },
                ColliderGeometry::Sphere(radius) => ColliderShape::Sphere { radius: *radius },
                ColliderGeometry::Capsule {
                    half_height,
                    radius,
                } => ColliderShape::Capsule {
                    half_height: *half_height,
                    radius: *radius,
                },
                ColliderGeometry::Cylinder {
                    half_height,
                    radius,
                } => ColliderShape::Cylinder {
                    half_height: *half_height,
                    radius: *radius,
                },
                ColliderGeometry::ConvexHull(vertices) => ColliderShape::ConvexHull {
                    vertices: vertices.iter().copied().map(Vec3::from_array).collect(),
                },
                ColliderGeometry::TriMesh {
                    vertices,
                    triangles,
                } => ColliderShape::TriMesh {
                    vertices: vertices.iter().copied().map(Vec3::from_array).collect(),
                    triangles: triangles.as_slice().into(),
                },
            };
            for body in &body_specs[range.clone()] {
                colliders.push(ColliderSpec {
                    body: body.id.clone(),
                    shape: shape.clone(),
                    local_transform: Transform {
                        translation: Vec3::from_array(config.offset),
                        rotation: Quat::from_euler(
                            EulerRot::XYZ,
                            config.rotation[0],
                            config.rotation[1],
                            config.rotation[2],
                        ),
                        ..Transform::default()
                    },
                    mass: config.mass,
                    density: config.density,
                    friction: config.friction,
                    restitution: config.restitution,
                    is_sensor: config.is_sensor,
                });
            }
        }
        let mut world = PhysicsWorldState::new(
            WorldConfig {
                gravity: Vec3::from_array(scene.world.gravity),
                fixed_dt: scene.world.fixed_dt,
                max_substeps: scene.world.max_substeps,
            },
            &body_specs,
            &colliders,
        )
        .map_err(|error| error.to_string())?;
        let mut characters = BTreeMap::new();
        for (name, config) in scene.characters {
            let body = single_id(config.body);
            world
                .add_character(&CharacterSpec {
                    body: body.clone(),
                    radius: config.radius,
                    half_height: config.half_height,
                    max_slope_deg: config.max_slope_deg,
                    step_height: config.step_height,
                    snap_to_ground: config.snap_to_ground,
                    jump_speed: config.jump_speed,
                })
                .map_err(|error| error.to_string())?;
            characters.insert(name, body);
        }
        let mut vehicles = BTreeMap::new();
        for (name, config) in scene.vehicles {
            let chassis = single_id(config.body);
            let chassis_pose = world
                .state(&chassis)
                .ok_or("physics.vehicle: chassis state is missing")?
                .transform;
            let mut wheels = Vec::with_capacity(4);
            let mut wheel_specs = Vec::with_capacity(4);
            for (index, wheel_name) in config.wheel_nodes.iter().enumerate() {
                let visual = visual(projected, wheel_name)?;
                let pose = decompose(visual.poses[0])?;
                wheel_specs.push(WheelSpec {
                    attachment: chassis_pose.rotation.inverse()
                        * (pose.translation - chassis_pose.translation)
                        + Vec3::Y * config.rest_length,
                    radius: config.wheel_radius,
                    rest_length: config.rest_length,
                    steerable: index < 2,
                    driven: index >= 2,
                });
                wheels.push(WheelBinding {
                    parts: visual.parts.clone(),
                    mesh_rotation: chassis_pose.rotation.inverse() * pose.rotation,
                    mesh_scale: pose.scale,
                });
            }
            world
                .add_vehicle(&VehicleSpec {
                    chassis: chassis.clone(),
                    wheels: wheel_specs
                        .try_into()
                        .map_err(|_| "physics.vehicle: expected four wheel specifications")?,
                    suspension_stiffness: config.suspension_stiffness,
                    suspension_damping: config.suspension_damping,
                    suspension_travel: config.suspension_travel,
                    max_steer_deg: config.max_steer_deg,
                    max_engine_force: config.max_engine_force,
                    max_brake_force: config.max_brake_force,
                })
                .map_err(|error| error.to_string())?;
            vehicles.insert(
                name,
                VehicleBinding {
                    chassis,
                    wheels: wheels
                        .try_into()
                        .map_err(|_| "physics.vehicle: expected four wheel bindings")?,
                },
            );
        }
        let authored_poses_can_change = compiled.description.components[component].scene.iter()
            .filter(|row| authored.iter().any(|binding| binding.visual == row.name))
            .any(|row| {
                row.kind == "instancedMesh"
                    || row.cpu.iter().any(|(key, value)| {
                        matches!(key.as_str(), "position" | "rotation" | "scale" | "yaw" | "pitch")
                            && !matches!(value, AgeSceneValue::Floats(_))
                    })
            });
        let mounted = Self {
            world,
            seed: scene.world.seed,
            body_order: body_specs.into_iter().map(|body| body.id).collect(),
            body_by_visual,
            bodies,
            authored,
            authored_poses_can_change,
            characters,
            vehicles,
            trigger_velocities,
            events: VecDeque::new(),
            total_events: 0,
        };
        mounted.synchronize(projected)?;
        Ok(mounted)
    }

    pub(super) fn synchronize(&self, projected: &mut ProjectedLightingEnv) -> Result<(), String> {
        synchronize(
            &self.world,
            &self.bodies,
            &self.body_by_visual,
            &self.vehicles,
            projected,
        )
    }

    pub(super) fn set_first_vehicle_handling(
        &mut self,
        handling: agp::physics3d::VehicleHandling,
    ) -> Result<(), String> {
        let Some((_, binding)) = self.vehicles.first_key_value() else {
            return Err("physics.vehicle: no active vehicle".into());
        };
        let chassis = binding.chassis.clone();
        self.world
            .set_vehicle_handling(&chassis, handling)
            .map_err(|error| error.to_string())
    }

    pub(super) fn first_vehicle_up_y(&self) -> Option<f32> {
        let (_, binding) = self.vehicles.first_key_value()?;
        self.world
            .state(&binding.chassis)
            .map(|state| (state.transform.rotation * Vec3::Y).y)
    }

    fn witness(&self) -> PhysicsWitness {
        let bodies = self
            .body_order
            .iter()
            .filter_map(|body| {
                let state = self.world.state(body)?;
                Some(BodyWitness {
                    body: body_ref(body),
                    pose: pose_witness(state.transform),
                    velocity: state.linear_velocity.to_array(),
                    sleeping: state.sleeping,
                })
            })
            .collect();
        let characters = self
            .characters
            .iter()
            .filter_map(|(name, body)| {
                let state = self.world.character_state(body)?;
                Some((
                    name.clone(),
                    CharacterWitness {
                        body: body_ref(body),
                        grounded: state.grounded,
                        sliding: state.sliding,
                    },
                ))
            })
            .collect();
        let vehicles = self
            .vehicles
            .iter()
            .filter_map(|(name, binding)| {
                let state = self.world.vehicle_state(&binding.chassis)?;
                Some((
                    name.clone(),
                    VehicleWitness {
                        chassis: body_ref(&binding.chassis),
                        speed: state.speed,
                        wheels: state.wheels.map(|wheel| WheelWitness {
                            pose: pose_witness(wheel.transform),
                            grounded: wheel.grounded,
                            suspension_length: wheel.suspension_length,
                        }),
                    },
                ))
            })
            .collect();
        PhysicsWitness {
            profile: CAP_AGE3D_RAPIER_PHYSICS,
            seed: self.seed,
            tick: self.world.tick(),
            body_count: self.world.body_count(),
            collider_count: self.world.collider_count(),
            bodies,
            characters,
            vehicles,
            total_events: self.total_events,
            events: self.events.iter().cloned().collect(),
        }
    }
}

impl LightingEnvSession {
    pub fn mount_physics(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        project_root: PathBuf,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let session = AgeSession::open_physics_modules(modules, entry).map_err(join)?;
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
        let physics =
            PhysicsScene::from_projected(session.compiled(), interaction.component, &mut current)?;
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
        mounted.physics = Some(physics);
        Ok(mounted)
    }

    pub fn physics_witness(&self) -> Option<PhysicsWitness> {
        self.physics.as_ref().map(PhysicsScene::witness)
    }

    pub fn has_physics(&self) -> bool {
        self.physics.is_some()
    }

    pub fn character_grounded(&self) -> Option<bool> {
        let physics = self.physics.as_ref()?;
        let (_, body) = physics.characters.first_key_value()?;
        Some(physics.world.character_state(body)?.grounded)
    }

    pub fn vehicle_speed(&self) -> Option<f32> {
        self.vehicle_telemetry().map(|vehicle| vehicle.speed)
    }

    pub fn vehicle_telemetry(&self) -> Option<VehicleTelemetry> {
        let physics = self.physics.as_ref()?;
        let (_, binding) = physics.vehicles.first_key_value()?;
        physics
            .world
            .vehicle_state(&binding.chassis)
            .map(|vehicle| VehicleTelemetry {
                speed: vehicle.speed,
                lateral_speed: vehicle.lateral_speed,
                drift_ratio: vehicle.drift_ratio,
                grounded_wheels: vehicle.grounded_wheels,
                position: vehicle.position,
                yaw: vehicle.yaw,
            })
    }

    pub fn reset_vehicle(
        &mut self,
        runtime: &mut SurfaceRuntime,
        position: Vec3,
        yaw: f32,
    ) -> Result<(), String> {
        let generation = self.next_generation(runtime)?;
        let physics = self
            .physics
            .as_mut()
            .ok_or("physics.world: no active physics")?;
        let (_, binding) = physics
            .vehicles
            .first_key_value()
            .ok_or("physics.vehicle: no active vehicle")?;
        let chassis = binding.chassis.clone();
        physics
            .world
            .reset_vehicle(&chassis, position, yaw)
            .map_err(|error| error.to_string())?;
        let mut candidate = self.current.clone();
        synchronize(
            &physics.world,
            &physics.bodies,
            &physics.body_by_visual,
            &physics.vehicles,
            &mut candidate,
        )?;
        candidate.advance_camera(&self.current, CameraControlInput::default(), 0.0)?;
        let uploads = publish(
            runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, self.elapsed,
        )?;
        self.current = candidate;
        self.generation = generation;
        self.mesh_uploads += uploads;
        Ok(())
    }

    pub fn physics_events_since(&self, cursor: u64) -> (u64, Vec<EventWitness>) {
        let Some(physics) = self.physics.as_ref() else {
            return (cursor, Vec::new());
        };
        let end = physics.total_events;
        if end <= cursor {
            return (end, Vec::new());
        }
        let len = physics.events.len() as u64;
        let oldest = end.saturating_sub(len);
        let skip = cursor.saturating_sub(oldest) as usize;
        let events = physics.events.iter().skip(skip).cloned().collect();
        (end, events)
    }

    pub fn node_world_position(&self, name: &str) -> Option<Vec3> {
        self.current
            .physics_visuals
            .get(name)
            .and_then(|row| row.mounted_pose(&self.current).map(|pose| pose.w_axis.truncate()).or_else(|| row.origin()))
    }

    pub fn physics_raycast(
        &self,
        origin: Vec3,
        direction: Vec3,
        range: f32,
    ) -> Result<Option<PhysicsHit>, String> {
        self.physics
            .as_ref()
            .ok_or("physics.world: no active physics")?
            .world
            .raycast(origin, direction, range, true)
            .map_err(|error| error.to_string())
    }

    pub fn physics_shapecast(
        &self,
        shape: SweepShape,
        origin: Vec3,
        direction: Vec3,
        range: f32,
    ) -> Result<Option<PhysicsHit>, String> {
        self.physics
            .as_ref()
            .ok_or("physics.world: no active physics")?
            .world
            .shapecast(shape, origin, direction, range, true)
            .map_err(|error| error.to_string())
    }

    pub fn physics_command(
        &mut self,
        runtime: &mut SurfaceRuntime,
        command: PhysicsCommand,
    ) -> Result<(), String> {
        self.step_physics(
            runtime,
            0.0,
            CameraControlInput::default(),
            &[command],
            None,
        )
    }

    /// Launch the scene's declared projectile along the current view.
    pub fn launch_projectile(
        &mut self,
        runtime: &mut SurfaceRuntime,
        body: &str,
        speed: f32,
    ) -> Result<(), String> {
        let id = BodyId { name: body.to_owned(), instance: None };
        let dynamic = self.physics.as_ref().is_some_and(|physics| physics.world.is_dynamic(&id));
        if !dynamic || !speed.is_finite() || speed <= 0.0 {
            return Err("physics.projectile: expected a dynamic body and positive launch speed".into());
        }
        let camera = self.camera();
        let direction = (camera.target - camera.eye).normalize();
        let body = PhysicsBodyRef { name: id.name, instance: None };
        self.step_wave2(runtime, super::wave2::Wave2Input {
            messages: &["ProjectileLaunch"],
            physics: &[
                PhysicsCommand::TeleportBody {
                    body: body.clone(),
                    position: (camera.eye + direction * 0.68).to_array(),
                    rotation: Quat::IDENTITY.to_array(),
                },
                PhysicsCommand::SetLinearVelocity {
                    body, velocity: (direction * speed).to_array(),
                },
            ],
            ..Default::default()
        })
    }

    pub fn step_physics_input(
        &mut self,
        runtime: &mut SurfaceRuntime,
        seconds: f32,
        camera: CameraControlInput,
        input: PhysicsInput,
    ) -> Result<(), String> {
        let commands = {
            let physics = self
                .physics
                .as_mut()
                .ok_or("physics.world: no active physics")?;
            if let Some((_, binding)) = physics.vehicles.first_key_value() {
                let chassis = binding.chassis.clone();
                physics
                    .world
                    .set_vehicle_assist(&chassis, input.handbrake, input.boost)
                    .map_err(|error| error.to_string())?;
            }
            physics.input_commands(&self.current.camera, input)
        };
        let result = self.step_physics(runtime, seconds, camera, &commands, None);
        if let Some(physics) = self.physics.as_mut() {
            if let Some((_, binding)) = physics.vehicles.first_key_value() {
                let chassis = binding.chassis.clone();
                let _ = physics.world.set_vehicle_assist(&chassis, false, 0.0);
            }
        }
        result
    }

    pub(super) fn reset_physics(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
        let generation = self.next_generation(runtime)?;
        let compiled = self.session.compiled();
        let interaction = InteractionProfile::open(
            compiled,
            self.session.scene_modules(),
            self.session.scene_capabilities(),
        )?;
        let mut projected = project_interaction(
            &interaction,
            compiled,
            None,
            self.project_root.as_deref(),
            self.pixels,
            self.default_eye,
            self.default_vp,
            Some(&self.current),
        )?;
        let physics =
            PhysicsScene::from_projected(compiled, interaction.component, &mut projected)?;
        let uploads = publish(
            runtime, self.surface, &projected, &mut self.entity_layer, &self.poses, 0.0,
        )?;
        self.current = projected;
        self.physics = Some(physics);
        self.interaction = Some(interaction);
        self.elapsed = 0.0;
        self.generation = generation;
        self.mesh_uploads += uploads;
        self.reapply_vehicle_handling()?;
        Ok(())
    }

    pub(super) fn step_physics(
        &mut self,
        runtime: &mut SurfaceRuntime,
        seconds: f32,
        camera: CameraControlInput,
        commands: &[PhysicsCommand],
        dispatch: Option<Box<Dispatch<'_>>>,
    ) -> Result<(), String> {
        if self.wave2.is_some() {
            return self.step_wave2(
                runtime,
                super::wave2::Wave2Input {
                    seconds,
                    camera,
                    physics: commands,
                    ..Default::default()
                },
            );
        }
        let generation = self.next_generation(runtime)?;
        if !seconds.is_finite() || seconds < 0.0 {
            return Err("physics.step: invalid elapsed duration".into());
        }
        let profile = self
            .interaction
            .as_ref()
            .ok_or("physics.world: missing resident profile")?;
        let event_session = profile.events.as_ref();
        let limits = ExecLimits::default();
        let eye_y_offset = self.camera_eye_y_offset;
        let fov_override = self.camera_fov_override;
        let dynamic_poses = &self.poses.world;
        let physical = self
            .physics
            .as_mut()
            .ok_or("physics.world: no active physics")?;
        physical.apply_host_poses(dynamic_poses)?;
        let operation = || {
            let mut dispatch = dispatch;
            physical.advance(
                &self.current,
                seconds,
                commands,
                |time, observation| {
                    let should_project = match observation {
                        PhysicsObservation::Before => {
                            if let (Some(events), Some(dispatch)) = (event_session, dispatch.take())
                            {
                                dispatch(events, &limits)?;
                                true
                            } else {
                                false
                            }
                        }
                        PhysicsObservation::Fixed(fixed_events, animated) => {
                            if let Some(events) = event_session {
                                for event in fixed_events {
                                    events.physics_event(
                                        message(event.kind),
                                        &body_ref(&event.first),
                                        &body_ref(&event.second),
                                        &limits,
                                    )?;
                                }
                            }
                            animated || (event_session.is_some() && !fixed_events.is_empty())
                        }
                        PhysicsObservation::Final => true,
                    };
                    if !should_project {
                        return Ok(PhysicsProjection::Keep);
                    }
                    project_interaction(
                        profile,
                        self.session.compiled(),
                        time,
                        self.project_root.as_deref(),
                        self.pixels,
                        self.default_eye,
                        self.default_vp,
                        Some(&self.current),
                    )
                    .map(PhysicsProjection::Replace)
                },
                |candidate, world| {
                    candidate.advance_camera_with_overrides(
                        &self.current,
                        camera,
                        seconds,
                        eye_y_offset,
                        fov_override,
                    )?;
                    super::LightingEnvSession::apply_pose_map(dynamic_poses, candidate);
                    let elapsed = world.map_or(self.elapsed + seconds, |w| {
                        (w.tick() as f64 * f64::from(w.fixed_dt())) as f32
                    });
                    publish(
                        runtime, self.surface, candidate, &mut self.entity_layer, &self.poses, elapsed,
                    )
                },
            )
        };
        let (candidate, uploads) = match event_session {
            Some(events) => events.transaction(&limits, operation),
            None => operation(),
        }?;
        self.current = candidate;
        self.elapsed = physical.elapsed();
        self.generation = generation;
        self.mesh_uploads += uploads;
        Ok(())
    }
}

pub(super) enum PhysicsObservation<'a> {
    Before,
    Fixed(&'a [PhysicsEvent], bool),
    Final,
}

pub(super) enum PhysicsProjection {
    Keep,
    Defer,
    Replace(ProjectedLightingEnv),
}

impl PhysicsScene {
    pub(super) fn needs_substep_projection(&self) -> bool {
        self.authored_poses_can_change
    }

    pub(super) fn input_commands(
        &self,
        camera: &agp::render3d::Camera3d,
        input: PhysicsInput,
    ) -> Vec<PhysicsCommand> {
        let mut commands = Vec::new();
        if let Some((name, _)) = self.characters.first_key_value() {
            let forward = camera.target - camera.eye;
            let forward = Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
            let right = forward.cross(Vec3::Y);
            let speed = if input.boost > 0.0 {
                4.0 + 4.5 * input.boost.clamp(0.0, 1.0)
            } else {
                4.0
            };
            let velocity =
                (forward * input.forward + right * input.strafe).clamp_length_max(1.0) * speed;
            commands.push(PhysicsCommand::CharacterMove {
                id: name.clone(),
                velocity: velocity.to_array(),
                jump: input.jump,
            });
        }
        if let Some((name, _)) = self.vehicles.first_key_value() {
            commands.push(PhysicsCommand::VehicleDrive {
                id: name.clone(),
                throttle: input.forward,
                // Chassis forward is +Z (chase camera looks toward +Z, so screen-right is -X).
                // Rapier positive steering rotates +Z toward +X (left), so right strafe (+1) negates steer.
                steer: -input.strafe,
                brake: f32::from(u8::from(input.brake)),
            });
        }
        commands
    }

    pub(super) fn apply_host_poses(
        &mut self,
        poses: &BTreeMap<String, (Vec3, Quat, Vec3)>,
    ) -> Result<(), String> {
        if poses.is_empty() {
            return Ok(());
        }
        apply_host_poses_to_world(&mut self.world, &self.body_by_visual, poses)
    }

    pub(super) fn elapsed(&self) -> f32 {
        (self.world.tick() as f64 * f64::from(self.world.fixed_dt())) as f32
    }

    pub(super) fn advance<T>(
        &mut self,
        current: &ProjectedLightingEnv,
        seconds: f32,
        commands: &[PhysicsCommand],
        mut observe: impl FnMut(
            Option<f32>,
            PhysicsObservation<'_>,
        ) -> Result<PhysicsProjection, String>,
        finish: impl FnOnce(&mut ProjectedLightingEnv, Option<&PhysicsWorldState>) -> Result<T, String>,
    ) -> Result<(ProjectedLightingEnv, T), String> {
        let fixed_dt = f64::from(self.world.fixed_dt());
        let starting_tick = self.world.tick();
        let time = |tick: u64| (tick > 0).then_some((tick as f64 * fixed_dt) as f32);
        let time_varying = current.time_varying;
        let authored = &self.authored;
        let animated_bodies = time_varying
            && authored.iter().any(|binding| {
                current
                    .physics_visuals
                    .get(&binding.visual)
                    .is_some_and(|row| row.instanced)
            });
        let mut poses: Vec<_> = authored.iter().map(|binding| binding.pose).collect();
        let first = match observe(time(starting_tick), PhysicsObservation::Before)? {
            PhysicsProjection::Replace(frame) => Some(frame),
            PhysicsProjection::Keep => None,
            PhysicsProjection::Defer => return Err("physics.publish: initial projection cannot be deferred".into()),
        };
        let initial_changes = first
            .as_ref()
            .map(|frame| authored_changes(authored, &mut poses, frame))
            .transpose()?
            .unwrap_or_default();
        let observe = std::cell::RefCell::new(observe);
        let mut result = None;
        let step = self
            .world
            .advance_with_substeps(
                seconds,
                (first.map(|frame| (starting_tick, frame)), poses, false),
                |world| {
                    for (index, pose) in initial_changes {
                        world.teleport(&authored[index].body, pose)?;
                    }
                    for command in commands {
                        apply_command(world, &self.characters, &self.vehicles, command)?;
                    }
                    Ok(())
                },
                |world, (projection, poses, deferred), tick, fixed_events| {
                    for event in fixed_events.iter().filter(|event| event.kind == PhysicsEventKind::TriggerEnter) {
                        if let Some(&delta) = self.trigger_velocities.get(&event.first.name) {
                            world.add_trigger_velocity(&event.second, delta).map_err(|error| error.to_string())?;
                        }
                    }
                    match (observe.borrow_mut())(
                        time(tick),
                        PhysicsObservation::Fixed(fixed_events, animated_bodies),
                    )? {
                        PhysicsProjection::Keep => {}
                        PhysicsProjection::Defer => *deferred = true,
                        PhysicsProjection::Replace(frame) => {
                            for (index, pose) in authored_changes(authored, poses, &frame)? {
                                world
                                    .teleport(&authored[index].body, pose)
                                    .map_err(|error| error.to_string())?;
                            }
                            *projection = Some((tick, frame));
                            *deferred = false;
                        }
                    }
                    Ok(())
                },
                |world, step, (projection, poses, deferred)| {
                    let mut candidate = match projection {
                        Some((tick, frame)) if !deferred && (!time_varying || tick == step.tick) => frame,
                        _ if deferred || (time_varying && step.substeps > 0) => {
                            match (observe.borrow_mut())(time(step.tick), PhysicsObservation::Final)? {
                                PhysicsProjection::Replace(frame) => frame,
                                _ => return Err("physics.publish: missing final projection".into()),
                            }
                        }
                        _ => current.clone(),
                    };
                    synchronize(
                        world,
                        &self.bodies,
                        &self.body_by_visual,
                        &self.vehicles,
                        &mut candidate,
                    )?;
                    let value = finish(&mut candidate, Some(world))?;
                    result = Some((candidate, value, poses));
                    Ok(())
                },
            )
            .map_err(|error| error.to_string())?;
        let (candidate, value, poses) = result.ok_or("physics.publish: missing projected frame")?;
        for (binding, pose) in self.authored.iter_mut().zip(poses) {
            binding.pose = pose;
        }
        for event in &step.events {
            if self.events.len() == EVENT_HISTORY_LIMIT {
                self.events.pop_front();
            }
            self.events.push_back(event_witness(event));
            self.total_events += 1;
        }
        Ok((candidate, value))
    }
}

fn authored_changes(
    bindings: &[AuthoredBinding],
    poses: &mut [Mat4],
    projected: &ProjectedLightingEnv,
) -> Result<Vec<(usize, Transform)>, String> {
    let mut changes = Vec::new();
    for (index, (binding, pose)) in bindings.iter().zip(poses).enumerate() {
        let matrix = *visual(projected, &binding.visual)?
            .poses
            .get(binding.item)
            .ok_or("physics.pose: missing authored instance")?;
        if matrix != *pose {
            *pose = matrix;
            changes.push((index, decompose(matrix)?));
        }
    }
    Ok(changes)
}

fn synchronize(
    world: &PhysicsWorldState,
    body_bindings: &[PhysicsRenderBinding],
    body_by_visual: &BTreeMap<String, BodyId>,
    vehicles: &BTreeMap<String, VehicleBinding>,
    projected: &mut ProjectedLightingEnv,
) -> Result<(), String> {
    projected
        .frame
        .apply_body_transforms(world, body_bindings)
        .map_err(|error| error.to_string())?;
    for vehicle in vehicles.values() {
        let state = world
            .vehicle_state(&vehicle.chassis)
            .ok_or("physics.vehicle: missing staged state")?;
        for (wheel, binding) in state.wheels.iter().zip(&vehicle.wheels) {
            let pose = Transform {
                rotation: wheel.transform.rotation * binding.mesh_rotation,
                scale: binding.mesh_scale,
                ..wheel.transform
            };
            for &(batch, local) in &binding.parts {
                let item = projected
                    .frame
                    .batches
                    .get_mut(batch)
                    .and_then(|batch| batch.items.first_mut())
                    .ok_or("physics.vehicle: missing wheel draw item")?;
                let matrix = pose.to_matrix() * local;
                if !matrix.is_finite() {
                    return Err("physics.vehicle: non-finite wheel pose".into());
                }
                item.model = matrix;
            }
        }
    }
    if let Some((target, offset, track_heading)) = &projected.physics_camera_target {
        if let Some(body) = body_by_visual.get(target) {
            let body = world
                .state(body)
                .ok_or("physics.camera: missing target body")?;
            let pose = body.transform;
            projected.camera_target = pose.translation + *offset;
            projected.physics_camera_attached = true;
            if *track_heading {
                let forward = pose.rotation * Vec3::Z;
                let right = pose.rotation * Vec3::X;
                let yaw = (-forward.x).atan2(-forward.z);
                let bank = (-0.028 * body.linear_velocity.dot(right)).clamp(-0.18, 0.18);
                projected.physics_camera_heading = Some((yaw, bank));
            }
        } else if *track_heading {
            return Err(format!("physics.camera: follow_heading requires a rigid body for {target:?}"));
        }
    }
    Ok(())
}

fn visual<'a>(projected: &'a ProjectedLightingEnv, name: &str) -> Result<&'a VisualRow, String> {
    projected
        .physics_visuals
        .get(name)
        .filter(|row| !row.parts.is_empty() && !row.poses.is_empty())
        .ok_or_else(|| format!("physics.target: {name:?} has no mounted mesh"))
}

fn decompose(matrix: Mat4) -> Result<Transform, String> {
    let determinant = matrix.determinant();
    if !matrix.is_finite() || !determinant.is_finite() || determinant == 0.0 {
        return Err("physics.pose: singular or non-finite render transform".into());
    }
    let (scale, rotation, translation) = matrix.to_scale_rotation_translation();
    Ok(Transform {
        scale,
        rotation,
        translation,
    })
}

fn apply_command(
    world: &mut PhysicsWorldState,
    characters: &BTreeMap<String, BodyId>,
    vehicles: &BTreeMap<String, VehicleBinding>,
    command: &PhysicsCommand,
) -> Result<(), PhysicsError> {
    match command {
        PhysicsCommand::ApplyImpulse { body, impulse } => {
            world.apply_impulse(&from_ref(body), Vec3::from_array(*impulse))
        }
        PhysicsCommand::SetLinearVelocity { body, velocity } => {
            world.set_linear_velocity(&from_ref(body), Vec3::from_array(*velocity))
        }
        PhysicsCommand::TeleportBody {
            body,
            position,
            rotation,
        } => {
            let id = from_ref(body);
            let previous = world.state(&id).ok_or_else(|| {
                PhysicsError::invalid_input(format!("physics.body: unknown body {id:?}"))
            })?;
            world.teleport(
                &id,
                Transform {
                    translation: Vec3::from_array(*position),
                    rotation: Quat::from_array(*rotation),
                    ..previous.transform
                },
            )
        }
        PhysicsCommand::CharacterMove { id, velocity, jump } => {
            let body = characters.get(id).ok_or_else(|| {
                PhysicsError::invalid_input(format!("physics.character: unknown controller {id:?}"))
            })?;
            world.character_move(body, Vec3::from_array(*velocity), *jump)
        }
        PhysicsCommand::VehicleDrive {
            id,
            throttle,
            steer,
            brake,
        } => {
            let vehicle = vehicles.get(id).ok_or_else(|| {
                PhysicsError::invalid_input(format!("physics.vehicle: unknown controller {id:?}"))
            })?;
            world.vehicle_drive_basic(&vehicle.chassis, *throttle, *steer, *brake)
        }
    }
}

fn single_id(name: String) -> BodyId {
    BodyId {
        name,
        instance: None,
    }
}

pub(super) fn body_ref(body: &BodyId) -> PhysicsBodyRef {
    PhysicsBodyRef {
        name: body.name.clone(),
        instance: body.instance,
    }
}

fn from_ref(body: &PhysicsBodyRef) -> BodyId {
    BodyId {
        name: body.name.clone(),
        instance: body.instance,
    }
}

fn pose_witness(transform: Transform) -> PoseWitness {
    PoseWitness {
        position: transform.translation.to_array(),
        rotation: transform.rotation.to_array(),
    }
}

pub(super) fn message(kind: PhysicsEventKind) -> PhysicsMessage {
    match kind {
        PhysicsEventKind::CollisionStart => PhysicsMessage::CollisionStart,
        PhysicsEventKind::CollisionEnd => PhysicsMessage::CollisionEnd,
        PhysicsEventKind::TriggerEnter => PhysicsMessage::TriggerEnter,
        PhysicsEventKind::TriggerExit => PhysicsMessage::TriggerExit,
    }
}

fn event_witness(event: &PhysicsEvent) -> EventWitness {
    EventWitness {
        tick: event.tick,
        kind: message(event.kind).name(),
        first: body_ref(&event.first),
        second: body_ref(&event.second),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agp::physics3d::WorldConfig;
    use agp::render3d::Camera3d;

    #[test]
    fn input_commands_maps_right_strafe_to_right_turn_steer() {
        let mut vehicles = BTreeMap::new();
        vehicles.insert(
            "driver".to_owned(),
            VehicleBinding {
                chassis: single_id("car".to_owned()),
                wheels: std::array::from_fn(|_| WheelBinding {
                    parts: Vec::new(),
                    mesh_rotation: Quat::IDENTITY,
                    mesh_scale: Vec3::ONE,
                }),
            },
        );
        let scene = PhysicsScene {
            world: PhysicsWorldState::new(WorldConfig::default(), &[], &[]).unwrap(),
            seed: 0,
            body_order: Vec::new(),
            body_by_visual: BTreeMap::new(),
            bodies: Vec::new(),
            authored: Vec::new(),
            authored_poses_can_change: false,
            characters: BTreeMap::new(),
            vehicles,
            trigger_velocities: BTreeMap::new(),
            events: VecDeque::new(),
            total_events: 0,
        };
        let cam = Camera3d {
            eye: Vec3::new(0.0, 3.0, -8.0),
            target: Vec3::ZERO,
            up: Vec3::Y,
            projection: agp::render3d::Projection::Perspective {
                fov_y_deg: 60.0,
                aspect: 16.0 / 9.0,
                near: 0.1,
                far: 200.0,
            },
        };
        let right_cmds = scene.input_commands(
            &cam,
            PhysicsInput {
                forward: 1.0,
                strafe: 1.0,
                ..Default::default()
            },
        );
        assert!(matches!(
            right_cmds.as_slice(),
            [PhysicsCommand::VehicleDrive { throttle, steer, brake, .. }]
                if (*throttle - 1.0).abs() < 1e-6 && (*steer + 1.0).abs() < 1e-6 && *brake == 0.0
        ));
        let left_cmds = scene.input_commands(
            &cam,
            PhysicsInput {
                forward: 1.0,
                strafe: -1.0,
                ..Default::default()
            },
        );
        assert!(matches!(
            left_cmds.as_slice(),
            [PhysicsCommand::VehicleDrive { steer, .. }] if (*steer - 1.0).abs() < 1e-6
        ));
    }

    #[test]
    fn kinematic_rival_collision_emits_event_and_deflects_car() {
        use agp::physics3d::{BodyKind, BodySpec, ColliderShape, ColliderSpec};
        let floor = BodySpec {
            id: single_id("floor".to_owned()),
            kind: BodyKind::Fixed,
            transform: Transform {
                translation: Vec3::new(0.0, -0.5, 0.0),
                ..Transform::default()
            },
            linear_velocity: Vec3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.0,
            ccd_enabled: false,
        };
        let floor_col = ColliderSpec {
            body: floor.id.clone(),
            shape: ColliderShape::Box {
                half_extents: Vec3::new(80.0, 0.5, 80.0),
            },
            local_transform: Transform::default(),
            density: 1.0,
            friction: 0.9,
            restitution: 0.0,
            mass: None,
            is_sensor: false,
        };
        let car = BodySpec {
            id: single_id("car".to_owned()),
            kind: BodyKind::Dynamic,
            transform: Transform {
                translation: Vec3::new(0.0, 0.6, 0.0),
                ..Transform::default()
            },
            linear_velocity: Vec3::new(0.0, 0.0, 12.0),
            linear_damping: 0.0,
            angular_damping: 1.0,
            ccd_enabled: true,
        };
        let car_col = ColliderSpec {
            body: car.id.clone(),
            shape: ColliderShape::Box {
                half_extents: Vec3::new(0.9, 0.45, 2.0),
            },
            local_transform: Transform::default(),
            density: 1.0,
            friction: 0.3,
            restitution: 0.35,
            mass: Some(160.0),
            is_sensor: false,
        };
        let rival = BodySpec {
            id: single_id("rival_1_body".to_owned()),
            kind: BodyKind::Kinematic,
            transform: Transform {
                translation: Vec3::new(0.4, 0.6, 4.5),
                ..Transform::default()
            },
            linear_velocity: Vec3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.0,
            ccd_enabled: false,
        };
        let rival_col = ColliderSpec {
            body: rival.id.clone(),
            shape: ColliderShape::Box {
                half_extents: Vec3::new(0.9, 0.45, 2.0),
            },
            local_transform: Transform::default(),
            density: 1.0,
            friction: 0.25,
            restitution: 0.35,
            mass: None,
            is_sensor: false,
        };
        let mut world = PhysicsWorldState::new(
            WorldConfig::default(),
            &[floor, car.clone(), rival.clone()],
            &[floor_col, car_col, rival_col],
        )
        .unwrap();
        let dt = WorldConfig::default().fixed_dt;
        let mut saw_collision = false;
        for step in 0..24 {
            let rival_z = 4.5 - step as f32 * 0.08;
            world
                .teleport(
                    &rival.id,
                    Transform {
                        translation: Vec3::new(0.4, 0.6, rival_z),
                        ..Transform::default()
                    },
                )
                .unwrap();
            let result = world.advance(dt).unwrap();
            if result.events.iter().any(|ev| {
                ev.kind == PhysicsEventKind::CollisionStart
                    && ((ev.first == car.id && ev.second == rival.id)
                        || (ev.first == rival.id && ev.second == car.id))
            }) {
                saw_collision = true;
            }
        }
        assert!(saw_collision, "expected CollisionStart between dynamic car and kinematic rival");
        let car_state = world.state(&car.id).unwrap();
        assert!(
            car_state.transform.rotation * Vec3::Y != Vec3::ZERO
                && (car_state.transform.rotation * Vec3::Y).y > 0.7,
            "car flipped after rival bump: {:?}",
            car_state.transform.rotation
        );
    }

    #[test]
    fn host_pose_teleports_kinematic_but_not_dynamic_and_collides() {
        use agp::physics3d::{BodyKind, BodySpec, ColliderShape, ColliderSpec};
        let floor = BodySpec {
            id: single_id("floor".to_owned()),
            kind: BodyKind::Fixed,
            transform: Transform {
                translation: Vec3::new(0.0, -0.5, 0.0),
                ..Transform::default()
            },
            linear_velocity: Vec3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.0,
            ccd_enabled: false,
        };
        let floor_col = ColliderSpec {
            body: floor.id.clone(),
            shape: ColliderShape::Box {
                half_extents: Vec3::new(80.0, 0.5, 80.0),
            },
            local_transform: Transform::default(),
            density: 1.0,
            friction: 0.9,
            restitution: 0.0,
            mass: None,
            is_sensor: false,
        };
        let car = BodySpec {
            id: single_id("car".to_owned()),
            kind: BodyKind::Dynamic,
            transform: Transform {
                translation: Vec3::new(0.0, 0.6, 0.0),
                ..Transform::default()
            },
            linear_velocity: Vec3::new(0.0, 0.0, 12.0),
            linear_damping: 0.0,
            angular_damping: 1.0,
            ccd_enabled: true,
        };
        let car_col = ColliderSpec {
            body: car.id.clone(),
            shape: ColliderShape::Box {
                half_extents: Vec3::new(0.9, 0.45, 2.0),
            },
            local_transform: Transform::default(),
            density: 1.0,
            friction: 0.3,
            restitution: 0.35,
            mass: Some(160.0),
            is_sensor: false,
        };
        let rival = BodySpec {
            id: single_id("rival_1_body".to_owned()),
            kind: BodyKind::Kinematic,
            transform: Transform {
                translation: Vec3::new(0.4, 0.6, 4.5),
                ..Transform::default()
            },
            linear_velocity: Vec3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.0,
            ccd_enabled: false,
        };
        let rival_col = ColliderSpec {
            body: rival.id.clone(),
            shape: ColliderShape::Box {
                half_extents: Vec3::new(0.9, 0.45, 2.0),
            },
            local_transform: Transform::default(),
            density: 1.0,
            friction: 0.25,
            restitution: 0.35,
            mass: None,
            is_sensor: false,
        };
        let mut world = PhysicsWorldState::new(
            WorldConfig::default(),
            &[floor, car.clone(), rival.clone()],
            &[floor_col, car_col, rival_col],
        )
        .unwrap();
        let mut body_by_visual = BTreeMap::new();
        body_by_visual.insert("car".to_owned(), car.id.clone());
        body_by_visual.insert("rival_1".to_owned(), rival.id.clone());

        let dt = WorldConfig::default().fixed_dt;
        let mut saw_collision = false;
        for step in 0..24 {
            let rival_z = 4.5 - step as f32 * 0.08;
            let mut poses = BTreeMap::new();
            poses.insert(
                "car".to_owned(),
                (Vec3::new(99.0, 99.0, 99.0), Quat::IDENTITY, Vec3::ONE),
            );
            poses.insert(
                "rival_1".to_owned(),
                (Vec3::new(0.4, 0.6, rival_z), Quat::IDENTITY, Vec3::splat(2.0)),
            );
            apply_host_poses_to_world(&mut world, &body_by_visual, &poses).unwrap();

            let rival_state = world.state(&rival.id).unwrap();
            assert!((rival_state.transform.translation.z - rival_z).abs() < 1e-4);
            assert_eq!(rival_state.transform.scale, Vec3::ONE);

            let car_state = world.state(&car.id).unwrap();
            assert!(car_state.transform.translation.y < 5.0);

            let result = world.advance(dt).unwrap();
            if result.events.iter().any(|ev| {
                ev.kind == PhysicsEventKind::CollisionStart
                    && ((ev.first == car.id && ev.second == rival.id)
                        || (ev.first == rival.id && ev.second == car.id))
            }) {
                saw_collision = true;
            }
        }
        assert!(
            saw_collision,
            "expected CollisionStart when driving kinematic rival via apply_host_poses_to_world"
        );
    }
}

pub(super) fn apply_host_poses_to_world(
    world: &mut PhysicsWorldState,
    body_by_visual: &BTreeMap<String, BodyId>,
    poses: &BTreeMap<String, (Vec3, Quat, Vec3)>,
) -> Result<(), String> {
    for (node_name, &(pos, rot, _host_scale)) in poses {
        let Some(body_id) = body_by_visual.get(node_name) else {
            continue;
        };
        if world.is_dynamic(body_id) {
            continue;
        }
        let Some(state) = world.state(body_id) else {
            continue;
        };
        world
            .teleport(
                body_id,
                Transform {
                    translation: pos,
                    rotation: rot,
                    scale: state.transform.scale,
                },
            )
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}
