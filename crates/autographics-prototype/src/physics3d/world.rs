use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use glam::Vec3;
use rapier3d::prelude::{
    ActiveCollisionTypes, ActiveEvents, ChannelEventCollector, ColliderBuilder, ColliderHandle,
    CollisionEvent, PhysicsWorld, RigidBodyBuilder, RigidBodyHandle, SharedShape,
};

use super::math_bridge::{
    from_physics_pose, from_physics_vector, to_physics_pose, to_physics_vector,
};
use crate::core::scene::Transform;

use super::{character::Character, vehicle::Vehicle};

const MAX_BODIES: usize = 4_096;
const MAX_COLLIDERS: usize = 8_192;
const MAX_MESH_VERTICES: usize = 65_536;
const MAX_SUBSTEPS: u8 = 32;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldConfig {
    pub gravity: Vec3,
    pub fixed_dt: f32,
    pub max_substeps: u8,
}

impl Default for WorldConfig {
    fn default() -> Self {
        Self {
            gravity: Vec3::new(0.0, -9.81, 0.0),
            fixed_dt: 1.0 / 60.0,
            max_substeps: 4,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct BodyId {
    pub name: String,
    pub instance: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyKind {
    Fixed,
    Dynamic,
    Kinematic,
}

#[derive(Debug, Clone)]
pub struct BodySpec {
    pub id: BodyId,
    pub kind: BodyKind,
    pub transform: Transform,
    pub linear_velocity: Vec3,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub ccd_enabled: bool,
}

#[derive(Debug, Clone)]
pub enum ColliderShape {
    Box {
        half_extents: Vec3,
    },
    Sphere {
        radius: f32,
    },
    Capsule {
        half_height: f32,
        radius: f32,
    },
    Cylinder {
        half_height: f32,
        radius: f32,
    },
    ConvexHull {
        vertices: Arc<[Vec3]>,
    },
    TriMesh {
        vertices: Arc<[Vec3]>,
        triangles: Arc<[[u32; 3]]>,
    },
}

#[derive(Debug, Clone)]
pub struct ColliderSpec {
    pub body: BodyId,
    pub shape: ColliderShape,
    pub local_transform: Transform,
    pub mass: Option<f32>,
    pub density: f32,
    pub friction: f32,
    pub restitution: f32,
    pub is_sensor: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyState {
    pub transform: Transform,
    pub linear_velocity: Vec3,
    pub sleeping: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PhysicsEventKind {
    CollisionStart,
    CollisionEnd,
    TriggerEnter,
    TriggerExit,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PhysicsEvent {
    pub tick: u64,
    pub first: BodyId,
    pub second: BodyId,
    pub kind: PhysicsEventKind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhysicsStep {
    pub substeps: u8,
    pub tick: u64,
    pub events: Vec<PhysicsEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhysicsError(pub(super) String);

impl fmt::Display for PhysicsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for PhysicsError {}

impl PhysicsError {
    pub fn invalid_input(reason: String) -> Self {
        Self(reason)
    }
}

#[derive(Clone)]
struct BodyBinding {
    handle: RigidBodyHandle,
    scale: Vec3,
}

struct ColliderBinding {
    body: BodyId,
    sensor: bool,
}

pub struct PhysicsWorldState {
    config: WorldConfig,
    pub(super) world: PhysicsWorld,
    bodies: Arc<BTreeMap<BodyId, BodyBinding>>,
    colliders: Arc<HashMap<ColliderHandle, ColliderBinding>>,
    pub(super) characters: BTreeMap<BodyId, Character>,
    pub(super) vehicles: BTreeMap<BodyId, Vehicle>,
    accumulator: f64,
    tick: u64,
    refresh_queries: bool,
}

impl PhysicsWorldState {
    pub fn new(
        config: WorldConfig,
        bodies: &[BodySpec],
        colliders: &[ColliderSpec],
    ) -> Result<Self, PhysicsError> {
        if !config.gravity.is_finite()
            || !(1.0 / 240.0..=1.0 / 30.0).contains(&config.fixed_dt)
            || !(1..=MAX_SUBSTEPS).contains(&config.max_substeps)
        {
            return Err(PhysicsError(
                "physics.world: invalid gravity or fixed step budget".into(),
            ));
        }
        if bodies.len() > MAX_BODIES || colliders.len() > MAX_COLLIDERS {
            return Err(PhysicsError(
                "physics.budget: too many rigid bodies or colliders".into(),
            ));
        }

        let mut world = PhysicsWorld::new();
        world.gravity = to_physics_vector(config.gravity);
        world.integration_parameters.dt = config.fixed_dt;
        let mut bindings = BTreeMap::new();
        for body in bodies {
            if body.id.name.is_empty() || bindings.contains_key(&body.id) {
                return Err(PhysicsError(format!(
                    "physics.body: duplicate or empty ID {:?}",
                    body.id
                )));
            }
            validate_transform(body.transform)?;
            if !body.linear_velocity.is_finite()
                || !nonnegative(body.linear_damping)
                || !nonnegative(body.angular_damping)
            {
                return Err(PhysicsError(format!(
                    "physics.body: invalid velocity or damping for {:?}",
                    body.id
                )));
            }
            let builder = match body.kind {
                BodyKind::Fixed => RigidBodyBuilder::fixed(),
                BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
                BodyKind::Kinematic => RigidBodyBuilder::kinematic_position_based(),
            };
            let handle = world.insert_body(
                builder
                    .pose(to_physics_pose(body.transform))
                    .linvel(to_physics_vector(body.linear_velocity))
                    .linear_damping(body.linear_damping)
                    .angular_damping(body.angular_damping)
                    .ccd_enabled(body.ccd_enabled),
            );
            bindings.insert(
                body.id.clone(),
                BodyBinding {
                    handle,
                    scale: body.transform.scale,
                },
            );
        }

        let mut collider_bindings = HashMap::with_capacity(colliders.len());
        let mut mesh_shapes = HashMap::new();
        for collider in colliders {
            let body = bindings.get(&collider.body).ok_or_else(|| {
                PhysicsError(format!(
                    "physics.collider: unknown body {:?}",
                    collider.body
                ))
            })?;
            let handle = world.insert_collider(
                collider_builder(collider, &mut mesh_shapes)?,
                Some(body.handle),
            );
            collider_bindings.insert(
                handle,
                ColliderBinding {
                    body: collider.body.clone(),
                    sensor: collider.is_sensor,
                },
            );
        }
        for (_, body) in world.bodies.iter_mut() {
            body.recompute_mass_properties_from_colliders(&world.colliders);
        }

        Ok(Self {
            config,
            world,
            bodies: Arc::new(bindings),
            colliders: Arc::new(collider_bindings),
            characters: BTreeMap::new(),
            vehicles: BTreeMap::new(),
            accumulator: 0.0,
            tick: 0,
            refresh_queries: true,
        })
    }

    pub fn body_count(&self) -> usize {
        self.bodies.len()
    }

    pub fn collider_count(&self) -> usize {
        self.colliders.len()
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn fixed_dt(&self) -> f32 {
        self.config.fixed_dt
    }

    pub fn reset(
        &mut self,
        bodies: &[BodySpec],
        colliders: &[ColliderSpec],
    ) -> Result<(), PhysicsError> {
        *self = Self::new(self.config, bodies, colliders)?;
        Ok(())
    }

    pub fn state(&self, id: &BodyId) -> Option<BodyState> {
        let binding = self.bodies.get(id)?;
        let body = self.world.bodies.get(binding.handle)?;
        Some(BodyState {
            transform: from_physics_pose(body.position(), binding.scale),
            linear_velocity: from_physics_vector(body.linvel()),
            sleeping: body.is_sleeping(),
        })
    }

    pub fn is_dynamic(&self, id: &BodyId) -> bool {
        self.handle(id).is_ok_and(|handle| self.world.bodies[handle].is_dynamic())
    }

    pub fn apply_impulse(&mut self, id: &BodyId, impulse: Vec3) -> Result<(), PhysicsError> {
        if !impulse.is_finite() {
            return Err(PhysicsError(
                "physics.impulse: expected a finite vector".into(),
            ));
        }
        let handle = self.handle(id)?;
        let mut body = self.world.bodies[handle].clone();
        body.apply_impulse(to_physics_vector(impulse), true);
        if !body.linvel().is_finite() {
            return Err(PhysicsError(
                "physics.impulse: resulting velocity is non-finite".into(),
            ));
        }
        self.world.bodies[handle] = body;
        Ok(())
    }

    pub fn set_linear_velocity(&mut self, id: &BodyId, velocity: Vec3) -> Result<(), PhysicsError> {
        if !velocity.is_finite() {
            return Err(PhysicsError(
                "physics.velocity: expected a finite vector".into(),
            ));
        }
        let handle = self.handle(id)?;
        self.world.bodies[handle].set_linvel(to_physics_vector(velocity), true);
        Ok(())
    }

    pub fn teleport(&mut self, id: &BodyId, transform: Transform) -> Result<(), PhysicsError> {
        validate_transform(transform)?;
        let handle = self.handle(id)?;
        self.world.bodies[handle].set_position(to_physics_pose(transform), true);
        if self.bodies[id].scale != transform.scale {
            Arc::make_mut(&mut self.bodies)
                .get_mut(id)
                .expect("body handle is registered")
                .scale = transform.scale;
        }
        self.refresh_queries = true;
        Ok(())
    }

    pub fn advance(&mut self, dt: f32) -> Result<PhysicsStep, PhysicsError> {
        self.advance_with(dt, |_, _| Ok(()))
    }

    /// Publish the new poses and events before committing the simulation tick.
    /// A rejected publication restores the previous solver and query state.
    pub fn advance_with(
        &mut self,
        dt: f32,
        publish: impl FnOnce(&Self, &PhysicsStep) -> Result<(), String>,
    ) -> Result<PhysicsStep, PhysicsError> {
        self.advance_with_input(dt, |_| Ok(()), publish)
    }

    pub fn advance_with_input(
        &mut self,
        dt: f32,
        prepare: impl FnOnce(&mut Self) -> Result<(), PhysicsError>,
        publish: impl FnOnce(&Self, &PhysicsStep) -> Result<(), String>,
    ) -> Result<PhysicsStep, PhysicsError> {
        self.advance_with_substeps(
            dt,
            (),
            prepare,
            |_, _, _, _| Ok(()),
            |world, step, ()| publish(world, step),
        )
    }

    /// Apply changes from each fixed tick before the next tick while retaining a
    /// single publication and solver checkpoint for the whole advance.
    pub fn advance_with_substeps<S>(
        &mut self,
        dt: f32,
        staged: S,
        prepare: impl FnOnce(&mut Self) -> Result<(), PhysicsError>,
        after_substep: impl FnMut(&mut Self, &mut S, u64, &[PhysicsEvent]) -> Result<(), String>,
        publish: impl FnOnce(&Self, &PhysicsStep, S) -> Result<(), String>,
    ) -> Result<PhysicsStep, PhysicsError> {
        if !nonnegative(dt) {
            return Err(PhysicsError(
                "physics.step: elapsed time must be finite and nonnegative".into(),
            ));
        }
        let fixed = f64::from(self.config.fixed_dt);
        let available = self.accumulator + f64::from(dt);
        // Authored f32 time and 60 copies of the f32 step can differ by a few ulps.
        let available_steps = (available / fixed + 1.0e-5).floor() as u8;
        let steps = available_steps.min(self.config.max_substeps);
        let checkpoint = Self {
            config: self.config,
            world: snapshot(&self.world),
            bodies: Arc::clone(&self.bodies),
            colliders: Arc::clone(&self.colliders),
            characters: self.characters.clone(),
            vehicles: self.vehicles.clone(),
            accumulator: self.accumulator,
            tick: self.tick,
            refresh_queries: self.refresh_queries,
        };
        let result = self.stage_step(steps, staged, prepare, after_substep, publish);
        match result {
            Ok(step) => {
                self.accumulator = (available - fixed * f64::from(steps)).max(0.0);
                self.tick = step.tick;
                Ok(step)
            }
            Err(error) => {
                *self = checkpoint;
                Err(error)
            }
        }
    }

    fn stage_step<S>(
        &mut self,
        steps: u8,
        mut staged: S,
        prepare: impl FnOnce(&mut Self) -> Result<(), PhysicsError>,
        mut after_substep: impl FnMut(&mut Self, &mut S, u64, &[PhysicsEvent]) -> Result<(), String>,
        publish: impl FnOnce(&Self, &PhysicsStep, S) -> Result<(), String>,
    ) -> Result<PhysicsStep, PhysicsError> {
        prepare(self)?;
        let (collector, collisions) = collision_channel();
        let mut events = Vec::new();
        for step in 1..=steps {
            let mut preview = (self.refresh_queries
                && (!self.characters.is_empty() || !self.vehicles.is_empty()))
            .then(|| {
                let mut world = snapshot(&self.world);
                world.detect_collisions(&(), &());
                world
            });
            for character in self.characters.values_mut() {
                character.step(&mut self.world, preview.as_ref(), self.config.fixed_dt);
            }
            for vehicle in self.vehicles.values_mut() {
                vehicle.step(&mut self.world, preview.as_mut(), self.config.fixed_dt);
            }
            self.world.step_with_events(&(), &collector);
            if !self.world.quarantine().is_empty() {
                return Err(PhysicsError(
                    "physics.step: solver rejected a non-finite state".into(),
                ));
            }
            self.refresh_queries = false;
            let tick = self.tick + u64::from(step);
            let mut fixed_events = self.collect_events(&collisions, tick);
            fixed_events.sort();
            after_substep(self, &mut staged, tick, &fixed_events)
                .map_err(|reason| PhysicsError(format!("physics.substep: {reason}")))?;
            events.extend(fixed_events);
        }
        let step = PhysicsStep {
            substeps: steps,
            tick: self.tick + u64::from(steps),
            events,
        };
        publish(self, &step, staged)
            .map_err(|reason| PhysicsError(format!("physics.publish: {reason}")))?;
        Ok(step)
    }

    pub(super) fn body_for_collider(&self, handle: ColliderHandle) -> Option<&BodyId> {
        self.colliders.get(&handle).map(|record| &record.body)
    }

    pub(super) fn with_query_world<T>(&self, query: impl FnOnce(&PhysicsWorld) -> T) -> T {
        if self.refresh_queries {
            // Collision-only updates drain the modified-body queue without waking solver islands.
            let mut preview = snapshot(&self.world);
            preview.detect_collisions(&(), &());
            query(&preview)
        } else {
            query(&self.world)
        }
    }

    pub(super) fn handle(&self, id: &BodyId) -> Result<RigidBodyHandle, PhysicsError> {
        self.bodies
            .get(id)
            .map(|body| body.handle)
            .ok_or_else(|| PhysicsError(format!("physics.body: unknown body {id:?}")))
    }

    fn collect_events(&self, events: &Receiver<CollisionEvent>, tick: u64) -> Vec<PhysicsEvent> {
        events
            .try_iter()
            .filter_map(|event| {
                let mut first = self.colliders.get(&event.collider1())?;
                let mut second = self.colliders.get(&event.collider2())?;
                if (second.sensor && !first.sensor)
                    || (first.sensor == second.sensor && first.body > second.body)
                {
                    std::mem::swap(&mut first, &mut second);
                }
                let kind = match (event.sensor(), event.started()) {
                    (false, true) => PhysicsEventKind::CollisionStart,
                    (false, false) => PhysicsEventKind::CollisionEnd,
                    (true, true) => PhysicsEventKind::TriggerEnter,
                    (true, false) => PhysicsEventKind::TriggerExit,
                };
                Some(PhysicsEvent {
                    tick,
                    first: first.body.clone(),
                    second: second.body.clone(),
                    kind,
                })
            })
            .collect()
    }
}

fn collision_channel() -> (ChannelEventCollector, Receiver<CollisionEvent>) {
    let (collision_send, collision_recv) = mpsc::channel();
    let (force_send, _) = mpsc::channel();
    let (tear_send, _) = mpsc::channel();
    (
        ChannelEventCollector::new(collision_send, force_send, tear_send),
        collision_recv,
    )
}

fn snapshot(world: &PhysicsWorld) -> PhysicsWorld {
    // Rapier persists these sets and contact graphs; its pipelines and CCD solver are scratch.
    PhysicsWorld {
        gravity: world.gravity,
        integration_parameters: world.integration_parameters,
        islands: world.islands.clone(),
        broad_phase: world.broad_phase.clone(),
        narrow_phase: world.narrow_phase.clone(),
        bodies: world.bodies.clone(),
        colliders: world.colliders.clone(),
        impulse_joints: world.impulse_joints.clone(),
        multibody_joints: world.multibody_joints.clone(),
        ..PhysicsWorld::default()
    }
}

fn validate_transform(transform: Transform) -> Result<(), PhysicsError> {
    let length = transform.rotation.length_squared();
    if !transform.translation.is_finite()
        || !transform.scale.is_finite()
        || transform.scale.min_element() <= 0.0
        || !length.is_finite()
        || length <= f32::EPSILON
    {
        return Err(PhysicsError(
            "physics.pose: invalid position, rotation or scale".into(),
        ));
    }
    Ok(())
}

fn nonnegative(value: f32) -> bool {
    value.is_finite() && value >= 0.0
}

pub(super) fn positive(value: f32) -> bool {
    value.is_finite() && value > 0.0
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum MeshShapeKey {
    Hull(*const Vec3),
    TriMesh(*const Vec3, *const [u32; 3]),
}

fn collider_builder(
    spec: &ColliderSpec,
    mesh_shapes: &mut HashMap<MeshShapeKey, SharedShape>,
) -> Result<ColliderBuilder, PhysicsError> {
    validate_transform(spec.local_transform)?;
    if !nonnegative(spec.density)
        || !nonnegative(spec.friction)
        || !(0.0..=1.0).contains(&spec.restitution)
        || spec.mass.is_some_and(|mass| !positive(mass))
    {
        return Err(PhysicsError(
            "physics.collider: invalid mass, density, friction or restitution".into(),
        ));
    }
    let builder = match &spec.shape {
        ColliderShape::Box { half_extents }
            if half_extents.is_finite() && half_extents.min_element() > 0.0 =>
        {
            ColliderBuilder::cuboid(half_extents.x, half_extents.y, half_extents.z)
        }
        ColliderShape::Sphere { radius } if positive(*radius) => ColliderBuilder::ball(*radius),
        ColliderShape::Capsule {
            half_height,
            radius,
        } if positive(*half_height) && positive(*radius) => {
            ColliderBuilder::capsule_y(*half_height, *radius)
        }
        ColliderShape::Cylinder {
            half_height,
            radius,
        } if positive(*half_height) && positive(*radius) => {
            ColliderBuilder::cylinder(*half_height, *radius)
        }
        ColliderShape::ConvexHull { vertices } => {
            let key = MeshShapeKey::Hull(vertices.as_ptr());
            ColliderBuilder::new(mesh_shape(mesh_shapes, key, || {
                if !valid_vertices(vertices) {
                    return Err(PhysicsError(
                        "physics.collider: invalid hull vertices".into(),
                    ));
                }
                let points: Vec<_> = vertices.iter().copied().map(to_physics_vector).collect();
                SharedShape::convex_hull(&points).ok_or_else(|| {
                    PhysicsError("physics.collider: convex hull is degenerate".into())
                })
            })?)
        }
        ColliderShape::TriMesh {
            vertices,
            triangles,
        } => {
            let key = MeshShapeKey::TriMesh(vertices.as_ptr(), triangles.as_ptr());
            ColliderBuilder::new(mesh_shape(mesh_shapes, key, || {
                if !valid_vertices(vertices)
                    || triangles.is_empty()
                    || triangles
                        .iter()
                        .flatten()
                        .any(|index| *index as usize >= vertices.len())
                {
                    return Err(PhysicsError(
                        "physics.collider: invalid triangle mesh arrays".into(),
                    ));
                }
                SharedShape::trimesh(
                    vertices.iter().copied().map(to_physics_vector).collect(),
                    triangles.to_vec(),
                )
                .map_err(|error| {
                    PhysicsError(format!("physics.collider: invalid triangle mesh: {error}"))
                })
            })?)
        }
        _ => {
            return Err(PhysicsError(
                "physics.collider: invalid dimensions, vertices or triangle indices".into(),
            ))
        }
    };
    let builder = builder
        .position(to_physics_pose(spec.local_transform))
        .sensor(spec.is_sensor)
        .active_events(ActiveEvents::COLLISION_EVENTS)
        .friction(spec.friction)
        .restitution(spec.restitution);
    let builder = if spec.is_sensor {
        builder.active_collision_types(
            ActiveCollisionTypes::default()
                | ActiveCollisionTypes::KINEMATIC_FIXED
                | ActiveCollisionTypes::KINEMATIC_KINEMATIC,
        )
    } else {
        builder
    };
    Ok(match spec.mass {
        Some(mass) => builder.mass(mass),
        None => builder.density(if spec.is_sensor { 0.0 } else { spec.density }),
    })
}

fn mesh_shape(
    cache: &mut HashMap<MeshShapeKey, SharedShape>,
    key: MeshShapeKey,
    build: impl FnOnce() -> Result<SharedShape, PhysicsError>,
) -> Result<SharedShape, PhysicsError> {
    use std::collections::hash_map::Entry;
    // The input Arc allocations live for the entire admission pass.
    match cache.entry(key) {
        Entry::Occupied(entry) => Ok(entry.get().clone()),
        Entry::Vacant(entry) => Ok(entry.insert(build()?).clone()),
    }
}

fn valid_vertices(vertices: &[Vec3]) -> bool {
    !vertices.is_empty()
        && vertices.len() <= MAX_MESH_VERTICES
        && vertices.iter().all(|point| point.is_finite())
}
