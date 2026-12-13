//! Unified `rapier2d` world supporting sliding character motion, 2.5D elevation
//! clearance filtering, AutoBump colliders, sensors, and ray/overlap queries.

use std::collections::{BTreeSet, HashMap};

use rapier2d::control::{CharacterLength, KinematicCharacterController};
use rapier2d::math::{Pose, Vector};
use rapier2d::parry::query::{intersection_test, ShapeCastOptions};
use rapier2d::prelude::{
    ColliderBuilder, ColliderHandle, Group, ImpulseJointHandle, InteractionGroups,
    InteractionTestMode, PhysicsWorld, PrismaticJointBuilder, QueryFilter, Ray,
    RevoluteJointBuilder, RigidBodyBuilder, RigidBodyHandle, SharedShape, SpringJointBuilder,
};
use serde::{Deserialize, Serialize};

use crate::render2d::autobump::BumpShape;
use crate::render2d::primitives2d::ear_clip_triangulate;

use super::elevation::can_clear_obstacle;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BodyId2d(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyKind2d {
    Static,
    Dynamic,
    Kinematic,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape_type", rename_all = "snake_case")]
pub enum ColliderShape2d {
    Box { half_extents: [f32; 2] },
    Circle { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    ConvexPolygon { points: Vec<[f32; 2]> },
    ConcavePolygon { points: Vec<[f32; 2]> },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BodySpec2d {
    pub kind: BodyKind2d,
    pub pos: [f32; 2],
    pub shape: ColliderShape2d,
    #[serde(default)]
    pub is_sensor: bool,
    #[serde(default)]
    pub base_elevation: f32,
    #[serde(default)]
    pub height: f32,
    #[serde(default)]
    pub tag: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CharacterMove2d {
    pub pos: [f32; 2],
    pub effective_delta: [f32; 2],
    pub hit_obstacle: bool,
    pub overlapping_sensors: Vec<BodyId2d>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Physics2dHit {
    pub body_id: BodyId2d,
    pub point: [f32; 2],
    pub normal: [f32; 2],
    pub toi: f32,
}

/// 32-bit collision layer membership and interaction mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollisionLayerMask {
    pub layer: u32,
    pub mask: u32,
}

impl Default for CollisionLayerMask {
    fn default() -> Self {
        Self {
            layer: 1,
            mask: u32::MAX,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Joint2dId(pub u32);

/// 2D physics joint specification (`Pin` revolute, `Spring`, `Prismatic` slider, or `Groove` slot).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "joint_type", rename_all = "snake_case")]
pub enum Joint2dSpec {
    Pin {
        anchor_a: [f32; 2],
        anchor_b: [f32; 2],
    },
    Spring {
        rest_length: f32,
        stiffness: f32,
        damping: f32,
        anchor_a: [f32; 2],
        anchor_b: [f32; 2],
    },
    Prismatic {
        axis: [f32; 2],
        limits: [f32; 2],
        anchor_a: [f32; 2],
        anchor_b: [f32; 2],
    },
    Groove {
        anchor_a: [f32; 2],
        groove_start: [f32; 2],
        groove_end: [f32; 2],
    },
}

/// How a [`PhysicsArea2dSpec`] modifies gravity & linear damping (`Godot Area2D` space override).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpaceOverrideMode2d {
    #[default]
    Disabled,
    Combine,
    CombineReplace,
    Replace,
    ReplaceCombine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PhysicsArea2dId(pub u64);

/// 2D physics trigger zone capable of overriding gravity (directional or point attractor),
/// linear damping, and the active audio bus for bodies inside its bounds (`W2D-11`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsArea2dSpec {
    pub name: String,
    pub pos: [f32; 2],
    pub shape: ColliderShape2d,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub space_override: SpaceOverrideMode2d,
    #[serde(default)]
    pub gravity_override: Option<[f32; 2]>,
    #[serde(default)]
    pub gravity_is_point: bool,
    #[serde(default)]
    pub gravity_point_center: [f32; 2],
    #[serde(default)]
    pub gravity_point_strength: f32,
    #[serde(default)]
    pub linear_damp_override: Option<f32>,
    #[serde(default)]
    pub audio_bus_override: Option<String>,
}

/// Combined physical space properties resolved at a point from all overlapping areas.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct EffectiveSpace2d {
    pub gravity: [f32; 2],
    pub linear_damp: f32,
    pub audio_bus: Option<String>,
    pub active_areas: Vec<String>,
}

/// Enter/exit event emitted deterministically by [`PhysicsWorld2d::step_area_overlaps`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AreaOverlapEvent2d {
    pub area_id: PhysicsArea2dId,
    pub area_name: String,
    pub body_id: BodyId2d,
    pub entered: bool,
}

#[derive(Clone)]
pub struct PhysicsArea2dRecord {
    pub id: PhysicsArea2dId,
    pub spec: PhysicsArea2dSpec,
    shape: SharedShape,
}

#[derive(Clone, Debug)]
struct BodyRecord {
    rb: RigidBodyHandle,
    collider: ColliderHandle,
    shape: SharedShape,
    is_sensor: bool,
    base_elevation: f32,
    height: f32,
    layers: CollisionLayerMask,
    tag: String,
}

pub struct PhysicsWorld2d {
    world: PhysicsWorld,
    next_id: u32,
    next_joint_id: u32,
    next_area_id: u64,
    bodies: HashMap<BodyId2d, BodyRecord>,
    joints: HashMap<Joint2dId, ImpulseJointHandle>,
    areas: Vec<PhysicsArea2dRecord>,
    prev_area_overlaps: BTreeSet<(PhysicsArea2dId, BodyId2d)>,
    by_collider: HashMap<ColliderHandle, BodyId2d>,
    dirty_queries: bool,
}

impl Default for PhysicsWorld2d {
    fn default() -> Self {
        Self::new([0.0, 0.0])
    }
}

impl PhysicsWorld2d {
    pub fn new(gravity: [f32; 2]) -> Self {
        let mut world = PhysicsWorld::default();
        world.gravity = Vector::new(gravity[0], gravity[1]);
        Self {
            world,
            next_id: 1,
            next_joint_id: 1,
            next_area_id: 1,
            bodies: HashMap::new(),
            joints: HashMap::new(),
            areas: Vec::new(),
            prev_area_overlaps: BTreeSet::new(),
            by_collider: HashMap::new(),
            dirty_queries: true,
        }
    }

    pub fn add_body(&mut self, spec: BodySpec2d) -> Result<BodyId2d, String> {
        self.add_body_ex(spec, CollisionLayerMask::default(), false)
    }

    /// Adds a 2D body with explicit 32-bit `CollisionLayerMask` and continuous collision detection (CCD).
    pub fn add_body_ex(
        &mut self,
        spec: BodySpec2d,
        layers: CollisionLayerMask,
        ccd_enabled: bool,
    ) -> Result<BodyId2d, String> {
        if !spec.pos[0].is_finite() || !spec.pos[1].is_finite() {
            return Err("physics2d: non-finite body position".into());
        }
        let shared = build_shared_shape(&spec.shape)?;
        let mut rb_builder = match spec.kind {
            BodyKind2d::Static => RigidBodyBuilder::fixed(),
            BodyKind2d::Dynamic => RigidBodyBuilder::dynamic(),
            BodyKind2d::Kinematic => RigidBodyBuilder::kinematic_position_based(),
        };
        if ccd_enabled {
            rb_builder = rb_builder.ccd_enabled(true);
        }
        let rb = self
            .world
            .insert_body(rb_builder.pose(Pose::translation(spec.pos[0], spec.pos[1])));
        let groups = InteractionGroups::new(
            Group::from_bits_truncate(layers.layer),
            Group::from_bits_truncate(layers.mask),
            InteractionTestMode::And,
        );
        let collider = self.world.insert_collider(
            ColliderBuilder::new(shared.clone())
                .sensor(spec.is_sensor)
                .collision_groups(groups),
            Some(rb),
        );
        let id = BodyId2d(self.next_id);
        self.next_id += 1;
        self.by_collider.insert(collider, id);
        self.bodies.insert(
            id,
            BodyRecord {
                rb,
                collider,
                shape: shared,
                is_sensor: spec.is_sensor,
                base_elevation: spec.base_elevation,
                height: spec.height,
                layers,
                tag: spec.tag,
            },
        );
        self.dirty_queries = true;
        Ok(id)
    }

    pub fn add_joint(
        &mut self,
        a: BodyId2d,
        b: BodyId2d,
        spec: Joint2dSpec,
    ) -> Result<Joint2dId, String> {
        let rba = self
            .bodies
            .get(&a)
            .ok_or_else(|| format!("physics2d: unknown body {a:?}"))?
            .rb;
        let rbb = self
            .bodies
            .get(&b)
            .ok_or_else(|| format!("physics2d: unknown body {b:?}"))?
            .rb;
        let handle = match spec {
            Joint2dSpec::Pin { anchor_a, anchor_b } => {
                let j = RevoluteJointBuilder::new()
                    .local_anchor1(Vector::new(anchor_a[0], anchor_a[1]))
                    .local_anchor2(Vector::new(anchor_b[0], anchor_b[1]))
                    .build();
                self.world.impulse_joints.insert(rba, rbb, j, true)
            }
            Joint2dSpec::Spring {
                rest_length,
                stiffness,
                damping,
                anchor_a,
                anchor_b,
            } => {
                let j = SpringJointBuilder::new(rest_length.max(0.0), stiffness.max(0.0), damping.max(0.0))
                    .local_anchor1(Vector::new(anchor_a[0], anchor_a[1]))
                    .local_anchor2(Vector::new(anchor_b[0], anchor_b[1]))
                    .build();
                self.world.impulse_joints.insert(rba, rbb, j, true)
            }
            Joint2dSpec::Prismatic {
                axis,
                limits,
                anchor_a,
                anchor_b,
            } => {
                let ax_len = (axis[0] * axis[0] + axis[1] * axis[1]).sqrt().max(1e-5);
                let u_ax = Vector::new(axis[0] / ax_len, axis[1] / ax_len);
                let j = PrismaticJointBuilder::new(u_ax)
                    .local_anchor1(Vector::new(anchor_a[0], anchor_a[1]))
                    .local_anchor2(Vector::new(anchor_b[0], anchor_b[1]))
                    .limits([limits[0], limits[1]])
                    .build();
                self.world.impulse_joints.insert(rba, rbb, j, true)
            }
            Joint2dSpec::Groove {
                anchor_a,
                groove_start,
                groove_end,
            } => {
                let dx = groove_end[0] - groove_start[0];
                let dy = groove_end[1] - groove_start[1];
                let len = (dx * dx + dy * dy).sqrt().max(1e-5);
                let u_ax = Vector::new(dx / len, dy / len);
                let j = PrismaticJointBuilder::new(u_ax)
                    .local_anchor1(Vector::new(groove_start[0], groove_start[1]))
                    .local_anchor2(Vector::new(anchor_a[0], anchor_a[1]))
                    .limits([0.0, len])
                    .contacts_enabled(false)
                    .build();
                self.world.impulse_joints.insert(rba, rbb, j, true)
            }
        };
        let jid = Joint2dId(self.next_joint_id);
        self.next_joint_id += 1;
        self.joints.insert(jid, handle);
        Ok(jid)
    }

    pub fn joint_count(&self) -> usize {
        self.joints.len()
    }

    pub fn add_merged_tile_colliders(
        &mut self,
        rects: &[[i32; 4]],
        tile_w: f32,
        tile_h: f32,
        base_elev: f32,
        height: f32,
        tag: &str,
    ) -> Result<Vec<BodyId2d>, String> {
        let mut ids = Vec::with_capacity(rects.len());
        for &[x, y, w, h] in rects {
            let hw = (w as f32 * tile_w) * 0.5;
            let hh = (h as f32 * tile_h) * 0.5;
            let cx = x as f32 * tile_w + hw;
            let cy = y as f32 * tile_h + hh;
            let id = self.add_body(BodySpec2d {
                kind: BodyKind2d::Static,
                pos: [cx, cy],
                shape: ColliderShape2d::Box {
                    half_extents: [hw, hh],
                },
                is_sensor: false,
                base_elevation: base_elev,
                height,
                tag: tag.to_string(),
            })?;
            ids.push(id);
        }
        Ok(ids)
    }

    /// Convert a normalized `[0..1]` AutoBump shape into a static 2D collider in world space.
    pub fn add_autobump_body(
        &mut self,
        world_center: [f32; 2],
        world_size: [f32; 2],
        shape: &BumpShape,
        base_elev: f32,
        height: f32,
        tag: &str,
    ) -> Result<BodyId2d, String> {
        let top_left = [
            world_center[0] - world_size[0] * 0.5,
            world_center[1] - world_size[1] * 0.5,
        ];
        match shape {
            BumpShape::Aabb { min, max } => {
                let w = ((max[0] - min[0]).abs() * world_size[0]).max(0.02);
                let h = ((max[1] - min[1]).abs() * world_size[1]).max(0.02);
                let cx = top_left[0] + (min[0] + max[0]) * 0.5 * world_size[0];
                let cy = top_left[1] + (min[1] + max[1]) * 0.5 * world_size[1];
                self.add_body(BodySpec2d {
                    kind: BodyKind2d::Static,
                    pos: [cx, cy],
                    shape: ColliderShape2d::Box {
                        half_extents: [w * 0.5, h * 0.5],
                    },
                    is_sensor: false,
                    base_elevation: base_elev,
                    height,
                    tag: tag.to_string(),
                })
            }
            BumpShape::Capsule {
                half_height,
                radius,
                center,
            } => {
                let cx = top_left[0] + center[0] * world_size[0];
                let cy = top_left[1] + center[1] * world_size[1];
                self.add_body(BodySpec2d {
                    kind: BodyKind2d::Static,
                    pos: [cx, cy],
                    shape: ColliderShape2d::CapsuleY {
                        half_height: (*half_height * world_size[1]).max(0.01),
                        radius: (*radius * world_size[0]).max(0.01),
                    },
                    is_sensor: false,
                    base_elevation: base_elev,
                    height,
                    tag: tag.to_string(),
                })
            }
            BumpShape::ConvexPolygon { points } => {
                let local_pts: Vec<[f32; 2]> = points
                    .iter()
                    .map(|p| [(p[0] - 0.5) * world_size[0], (p[1] - 0.5) * world_size[1]])
                    .collect();
                self.add_body(BodySpec2d {
                    kind: BodyKind2d::Static,
                    pos: world_center,
                    shape: ColliderShape2d::ConvexPolygon { points: local_pts },
                    is_sensor: false,
                    base_elevation: base_elev,
                    height,
                    tag: tag.to_string(),
                })
            }
        }
    }

    pub fn body_pos(&self, id: BodyId2d) -> Option<[f32; 2]> {
        let rec = self.bodies.get(&id)?;
        let tr = self.world.bodies[rec.rb].position().translation;
        Some([tr.x, tr.y])
    }

    pub fn set_body_pos(&mut self, id: BodyId2d, pos: [f32; 2]) -> Result<(), String> {
        let rec = self
            .bodies
            .get(&id)
            .ok_or_else(|| format!("physics2d: unknown body {id:?}"))?;
        self.world.bodies[rec.rb].set_position(Pose::translation(pos[0], pos[1]), true);
        self.dirty_queries = true;
        Ok(())
    }

    pub fn body_tag(&self, id: BodyId2d) -> Option<&str> {
        self.bodies.get(&id).map(|r| r.tag.as_str())
    }

    pub fn body_velocity(&self, id: BodyId2d) -> Option<[f32; 2]> {
        let rec = self.bodies.get(&id)?;
        let v = self.world.bodies[rec.rb].linvel();
        Some([v.x, v.y])
    }

    pub fn set_body_velocity(&mut self, id: BodyId2d, vel: [f32; 2]) -> Result<(), String> {
        let rec = self
            .bodies
            .get(&id)
            .ok_or_else(|| format!("physics2d: unknown body {id:?}"))?;
        self.world.bodies[rec.rb].set_linvel(Vector::new(vel[0], vel[1]), true);
        Ok(())
    }

    pub fn collider_count(&self) -> usize {
        self.bodies.len()
    }

    /// Registers a `PhysicsArea2d` zone with gravity/damping/audio-bus overrides and overlap tracking.
    pub fn add_area(&mut self, spec: PhysicsArea2dSpec) -> Result<PhysicsArea2dId, String> {
        if !spec.pos[0].is_finite() || !spec.pos[1].is_finite() {
            return Err("physics2d: non-finite area position".into());
        }
        let shape = build_shared_shape(&spec.shape)?;
        let id = PhysicsArea2dId(self.next_area_id);
        self.next_area_id += 1;
        self.areas.push(PhysicsArea2dRecord { id, spec, shape });
        Ok(id)
    }

    pub fn area_count(&self) -> usize {
        self.areas.len()
    }

    pub fn area_specs(&self) -> impl Iterator<Item = &PhysicsArea2dSpec> {
        self.areas.iter().map(|r| &r.spec)
    }

    /// Evaluates combined gravity, linear damping, and audio bus overrides from overlapping areas at `pos`.
    pub fn evaluate_space_at(
        &self,
        pos: [f32; 2],
        default_gravity: [f32; 2],
        default_damp: f32,
    ) -> EffectiveSpace2d {
        let pt = Vector::new(pos[0], pos[1]);
        let mut hits: Vec<&PhysicsArea2dRecord> = self
            .areas
            .iter()
            .filter(|rec| {
                let pose = Pose::translation(rec.spec.pos[0], rec.spec.pos[1]);
                rec.shape.contains_point(&pose, pt)
            })
            .collect();
        hits.sort_by(|a, b| {
            b.spec
                .priority
                .cmp(&a.spec.priority)
                .then_with(|| a.id.cmp(&b.id))
        });

        let mut gravity = default_gravity;
        let mut linear_damp = default_damp;
        let mut audio_bus: Option<String> = None;
        let mut active_areas = Vec::with_capacity(hits.len());

        let area_gravity_vec = |rec: &PhysicsArea2dRecord| -> Option<[f32; 2]> {
            if rec.spec.gravity_is_point {
                let dx = rec.spec.gravity_point_center[0] - pos[0];
                let dy = rec.spec.gravity_point_center[1] - pos[1];
                let dist = (dx * dx + dy * dy).sqrt();
                if dist > 1e-4 {
                    let s = rec.spec.gravity_point_strength;
                    Some([dx / dist * s, dy / dist * s])
                } else {
                    Some([0.0, 0.0])
                }
            } else {
                rec.spec.gravity_override
            }
        };

        let mut base_resolved = false;
        let mut combined_grav = [0.0f32, 0.0f32];
        let mut combined_damp = 0.0f32;

        for rec in hits {
            active_areas.push(rec.spec.name.clone());
            if audio_bus.is_none() {
                if let Some(bus) = &rec.spec.audio_bus_override {
                    audio_bus = Some(bus.clone());
                }
            }
            if base_resolved {
                continue;
            }
            match rec.spec.space_override {
                SpaceOverrideMode2d::Disabled => {}
                SpaceOverrideMode2d::Combine => {
                    if let Some(g) = area_gravity_vec(rec) {
                        combined_grav[0] += g[0];
                        combined_grav[1] += g[1];
                    }
                    if let Some(d) = rec.spec.linear_damp_override {
                        combined_damp += d;
                    }
                }
                SpaceOverrideMode2d::CombineReplace => {
                    let g = area_gravity_vec(rec).unwrap_or([0.0, 0.0]);
                    let d = rec.spec.linear_damp_override.unwrap_or(0.0);
                    gravity = [combined_grav[0] + g[0], combined_grav[1] + g[1]];
                    linear_damp = combined_damp + d;
                    base_resolved = true;
                }
                SpaceOverrideMode2d::Replace => {
                    if let Some(g) = area_gravity_vec(rec) {
                        gravity = [g[0] + combined_grav[0], g[1] + combined_grav[1]];
                    }
                    if let Some(d) = rec.spec.linear_damp_override {
                        linear_damp = d + combined_damp;
                    }
                    base_resolved = true;
                }
                SpaceOverrideMode2d::ReplaceCombine => {
                    if let Some(g) = area_gravity_vec(rec) {
                        gravity = g;
                    }
                    if let Some(d) = rec.spec.linear_damp_override {
                        linear_damp = d;
                    }
                }
            }
        }

        if !base_resolved {
            gravity = [gravity[0] + combined_grav[0], gravity[1] + combined_grav[1]];
            linear_damp += combined_damp;
        }

        EffectiveSpace2d {
            gravity,
            linear_damp,
            audio_bus,
            active_areas,
        }
    }

    /// Evaluates current overlap pairs across all registered `PhysicsArea2d` zones and non-sensor bodies,
    /// returning deterministic `entered` / `exited` events since the previous step.
    pub fn step_area_overlaps(&mut self) -> Vec<AreaOverlapEvent2d> {
        let mut current = BTreeSet::new();
        let area_names: HashMap<PhysicsArea2dId, String> = self
            .areas
            .iter()
            .map(|a| (a.id, a.spec.name.clone()))
            .collect();

        for area in &self.areas {
            let area_pose = Pose::translation(area.spec.pos[0], area.spec.pos[1]);
            for (&bid, body) in &self.bodies {
                if body.is_sensor {
                    continue;
                }
                let body_pose = *self.world.bodies[body.rb].position();
                if intersection_test(
                    &area_pose,
                    area.shape.as_ref(),
                    &body_pose,
                    body.shape.as_ref(),
                )
                .map(|si| si != false.into())
                .unwrap_or(false)
                {
                    current.insert((area.id, bid));
                }
            }
        }

        let mut events = Vec::new();
        for &(area_id, body_id) in current.difference(&self.prev_area_overlaps) {
            if let Some(name) = area_names.get(&area_id) {
                events.push(AreaOverlapEvent2d {
                    area_id,
                    area_name: name.clone(),
                    body_id,
                    entered: true,
                });
            }
        }
        for &(area_id, body_id) in self.prev_area_overlaps.difference(&current) {
            if let Some(name) = area_names.get(&area_id) {
                events.push(AreaOverlapEvent2d {
                    area_id,
                    area_name: name.clone(),
                    body_id,
                    entered: false,
                });
            }
        }
        self.prev_area_overlaps = current;
        events
    }

    /// Sweeps a registered body's own `SharedShape` from `from_pos` along `delta`, returning
    /// the closest obstacle hit (`normal` always points away from the obstacle against travel).
    pub fn cast_body_shape(
        &mut self,
        id: BodyId2d,
        from_pos: [f32; 2],
        delta: [f32; 2],
        layer_mask: u32,
    ) -> Option<Physics2dHit> {
        let len = (delta[0] * delta[0] + delta[1] * delta[1]).sqrt();
        if !len.is_finite() || len <= 1e-6 {
            return None;
        }
        let ndir = [delta[0] / len, delta[1] / len];
        let (rb, shape) = {
            let rec = self.bodies.get(&id)?;
            (rec.rb, rec.shape.clone())
        };
        self.flush_queries();
        let filter_fn = |ch: ColliderHandle, _c: &rapier2d::prelude::Collider| -> bool {
            self.by_collider
                .get(&ch)
                .and_then(|bid| self.bodies.get(bid))
                .is_some_and(|r| (r.layers.layer & layer_mask) != 0)
        };
        let filter = QueryFilter::default()
            .exclude_sensors()
            .exclude_rigid_body(rb)
            .predicate(&filter_fn);
        let opts = ShapeCastOptions {
            max_time_of_impact: len,
            target_distance: 0.0,
            stop_at_penetration: true,
            compute_impact_geometry_on_penetration: true,
        };
        let (ch, hit) = self.world.cast_shape(
            &Pose::translation(from_pos[0], from_pos[1]),
            Vector::new(ndir[0], ndir[1]),
            shape.as_ref(),
            opts,
            filter,
        )?;
        let body_id = *self.by_collider.get(&ch)?;
        let n2 = [hit.normal2.x, hit.normal2.y];
        let n1 = [hit.normal1.x, hit.normal1.y];
        let mut normal = if n2[0] * n2[0] + n2[1] * n2[1] > 1e-5 {
            n2
        } else if n1[0] * n1[0] + n1[1] * n1[1] > 1e-5 {
            [-n1[0], -n1[1]]
        } else {
            [-ndir[0], -ndir[1]]
        };
        let nlen = (normal[0] * normal[0] + normal[1] * normal[1]).sqrt().max(1e-5);
        normal[0] /= nlen;
        normal[1] /= nlen;
        if normal[0] * ndir[0] + normal[1] * ndir[1] > 0.0 {
            normal[0] = -normal[0];
            normal[1] = -normal[1];
        }
        Some(Physics2dHit {
            body_id,
            point: [hit.witness1.x, hit.witness1.y],
            normal,
            toi: hit.time_of_impact,
        })
    }

    fn flush_queries(&mut self) {
        if self.dirty_queries {
            self.world.detect_collisions(&(), &());
            self.dirty_queries = false;
        }
    }

    fn blocks_at_elevation(&self, ch: ColliderHandle, entity_z: f32) -> bool {
        let Some(id) = self.by_collider.get(&ch) else {
            return true;
        };
        let Some(rec) = self.bodies.get(id) else {
            return true;
        };
        !can_clear_obstacle(entity_z, rec.base_elevation, rec.height)
    }

    fn sensor_overlaps_elevation(&self, ch: ColliderHandle, entity_z: f32) -> bool {
        let Some(id) = self.by_collider.get(&ch) else {
            return false;
        };
        let Some(rec) = self.bodies.get(id) else {
            return false;
        };
        if !rec.is_sensor {
            return false;
        }
        if rec.height <= 0.0 {
            true
        } else {
            entity_z >= rec.base_elevation - 0.1 && entity_z <= rec.base_elevation + rec.height + 0.5
        }
    }

    /// Move a character body with wall sliding and 2.5D elevation clearance filtering.
    pub fn move_character_2d(
        &mut self,
        id: BodyId2d,
        desired_delta: [f32; 2],
        entity_z: f32,
        dt: f32,
    ) -> Result<CharacterMove2d, String> {
        let (rb, self_collider, shape, cur_pose) = {
            let rec = self
                .bodies
                .get(&id)
                .ok_or_else(|| format!("physics2d: unknown body {id:?}"))?;
            (
                rec.rb,
                rec.collider,
                rec.shape.clone(),
                *self.world.bodies[rec.rb].position(),
            )
        };
        self.flush_queries();

        let desired_vec = Vector::new(desired_delta[0], desired_delta[1]);
        let filter_fn = |ch: ColliderHandle, _c: &rapier2d::prelude::Collider| -> bool {
            ch != self_collider && self.blocks_at_elevation(ch, entity_z)
        };
        let queries = self.world.query_pipeline_with_filter(
            QueryFilter::default()
                .exclude_sensors()
                .exclude_rigid_body(rb)
                .predicate(&filter_fn),
        );

        let controller = KinematicCharacterController {
            slide: true,
            offset: CharacterLength::Absolute(0.01),
            autostep: None,
            snap_to_ground: None,
            ..KinematicCharacterController::default()
        };
        let mut hit_obstacle = false;
        let movement = controller.move_shape(
            dt.max(1e-4),
            &queries,
            shape.as_ref(),
            &cur_pose,
            desired_vec,
            |_| {
                hit_obstacle = true;
            },
        );

        let new_pos = [
            cur_pose.translation.x + movement.translation.x,
            cur_pose.translation.y + movement.translation.y,
        ];
        let new_pose = Pose::translation(new_pos[0], new_pos[1]);
        self.world.bodies[rb].set_position(new_pose, true);
        self.dirty_queries = true;
        self.flush_queries();

        let sensor_filter_fn = |ch: ColliderHandle, _c: &rapier2d::prelude::Collider| -> bool {
            ch != self_collider && self.sensor_overlaps_elevation(ch, entity_z)
        };
        let sensor_queries = self.world.query_pipeline_with_filter(
            QueryFilter::default()
                .exclude_rigid_body(rb)
                .predicate(&sensor_filter_fn),
        );
        let mut overlapping_sensors = Vec::new();
        for (ch, _) in sensor_queries.intersect_shape(new_pose, shape.as_ref()) {
            if let Some(&sid) = self.by_collider.get(&ch) {
                overlapping_sensors.push(sid);
            }
        }
        overlapping_sensors.sort();
        overlapping_sensors.dedup();

        Ok(CharacterMove2d {
            pos: new_pos,
            effective_delta: [movement.translation.x, movement.translation.y],
            hit_obstacle,
            overlapping_sensors,
        })
    }

    pub fn raycast(
        &mut self,
        origin: [f32; 2],
        dir: [f32; 2],
        max_toi: f32,
        entity_z: f32,
        ignore: Option<BodyId2d>,
    ) -> Option<Physics2dHit> {
        let len2 = dir[0] * dir[0] + dir[1] * dir[1];
        if len2 <= f32::EPSILON || max_toi <= 0.0 {
            return None;
        }
        let inv = 1.0 / len2.sqrt();
        let ndir = [dir[0] * inv, dir[1] * inv];
        self.flush_queries();
        let ignore_rb = ignore.and_then(|id| self.bodies.get(&id).map(|r| r.rb));
        let filter_fn = |ch: ColliderHandle, _c: &rapier2d::prelude::Collider| -> bool {
            self.blocks_at_elevation(ch, entity_z)
        };
        let mut filter = QueryFilter::default()
            .exclude_sensors()
            .predicate(&filter_fn);
        if let Some(rb) = ignore_rb {
            filter = filter.exclude_rigid_body(rb);
        }
        let ray = Ray::new(Vector::new(origin[0], origin[1]), Vector::new(ndir[0], ndir[1]));
        let (ch, hit) = self
            .world
            .cast_ray_and_get_normal(&ray, max_toi, true, filter)?;
        let body_id = *self.by_collider.get(&ch)?;
        Some(Physics2dHit {
            body_id,
            point: [
                origin[0] + ndir[0] * hit.time_of_impact,
                origin[1] + ndir[1] * hit.time_of_impact,
            ],
            normal: [hit.normal.x, hit.normal.y],
            toi: hit.time_of_impact,
        })
    }

    /// 32-bit layer-masked raycast query.
    pub fn raycast_masked(
        &mut self,
        origin: [f32; 2],
        dir: [f32; 2],
        max_toi: f32,
        layer_mask: u32,
        ignore: Option<BodyId2d>,
    ) -> Option<Physics2dHit> {
        let len2 = dir[0] * dir[0] + dir[1] * dir[1];
        if len2 <= f32::EPSILON || max_toi <= 0.0 {
            return None;
        }
        let inv = 1.0 / len2.sqrt();
        let ndir = [dir[0] * inv, dir[1] * inv];
        self.flush_queries();
        let ignore_rb = ignore.and_then(|id| self.bodies.get(&id).map(|r| r.rb));
        let filter_fn = |ch: ColliderHandle, _c: &rapier2d::prelude::Collider| -> bool {
            self.by_collider
                .get(&ch)
                .and_then(|id| self.bodies.get(id))
                .is_some_and(|r| (r.layers.layer & layer_mask) != 0)
        };
        let mut filter = QueryFilter::default()
            .exclude_sensors()
            .predicate(&filter_fn);
        if let Some(rb) = ignore_rb {
            filter = filter.exclude_rigid_body(rb);
        }
        let ray = Ray::new(Vector::new(origin[0], origin[1]), Vector::new(ndir[0], ndir[1]));
        let (ch, hit) = self
            .world
            .cast_ray_and_get_normal(&ray, max_toi, true, filter)?;
        let body_id = *self.by_collider.get(&ch)?;
        Some(Physics2dHit {
            body_id,
            point: [
                origin[0] + ndir[0] * hit.time_of_impact,
                origin[1] + ndir[1] * hit.time_of_impact,
            ],
            normal: [hit.normal.x, hit.normal.y],
            toi: hit.time_of_impact,
        })
    }

    /// Swept circle shape cast (`ShapeCast2D` equivalent) with 32-bit layer mask filtering.
    pub fn shapecast_circle(
        &mut self,
        origin: [f32; 2],
        dir: [f32; 2],
        radius: f32,
        max_toi: f32,
        layer_mask: u32,
        ignore: Option<BodyId2d>,
    ) -> Option<Physics2dHit> {
        let len2 = dir[0] * dir[0] + dir[1] * dir[1];
        if len2 <= f32::EPSILON || max_toi <= 0.0 || radius <= 0.0 {
            return None;
        }
        let inv = 1.0 / len2.sqrt();
        let vel = Vector::new(dir[0] * inv, dir[1] * inv);
        self.flush_queries();
        let shape = SharedShape::ball(radius);
        let ignore_rb = ignore.and_then(|id| self.bodies.get(&id).map(|r| r.rb));
        let filter_fn = |ch: ColliderHandle, _c: &rapier2d::prelude::Collider| -> bool {
            self.by_collider
                .get(&ch)
                .and_then(|id| self.bodies.get(id))
                .is_some_and(|r| (r.layers.layer & layer_mask) != 0)
        };
        let mut filter = QueryFilter::default()
            .exclude_sensors()
            .predicate(&filter_fn);
        if let Some(rb) = ignore_rb {
            filter = filter.exclude_rigid_body(rb);
        }
        let (ch, hit) = self.world.cast_shape(
            &Pose::translation(origin[0], origin[1]),
            vel,
            shape.as_ref(),
            ShapeCastOptions::with_max_time_of_impact(max_toi),
            filter,
        )?;
        let body_id = *self.by_collider.get(&ch)?;
        Some(Physics2dHit {
            body_id,
            point: [hit.witness1.x, hit.witness1.y],
            normal: [hit.normal1.x, hit.normal1.y],
            toi: hit.time_of_impact,
        })
    }

    pub fn overlap_circle(
        &mut self,
        center: [f32; 2],
        radius: f32,
        entity_z: f32,
        include_sensors: bool,
    ) -> Vec<BodyId2d> {
        if radius <= 0.0 {
            return Vec::new();
        }
        self.flush_queries();
        let shape = SharedShape::ball(radius);
        let pose = Pose::translation(center[0], center[1]);
        let filter_fn = |ch: ColliderHandle, c: &rapier2d::prelude::Collider| -> bool {
            if c.is_sensor() {
                include_sensors && self.sensor_overlaps_elevation(ch, entity_z)
            } else {
                self.blocks_at_elevation(ch, entity_z)
            }
        };
        let queries = self
            .world
            .query_pipeline_with_filter(QueryFilter::default().predicate(&filter_fn));
        let mut out = Vec::new();
        for (ch, _) in queries.intersect_shape(pose, shape.as_ref()) {
            if let Some(&id) = self.by_collider.get(&ch) {
                out.push(id);
            }
        }
        out.sort();
        out.dedup();
        out
    }

    pub fn step(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.world.integration_parameters.dt = dt;
        self.world.step();
        self.dirty_queries = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_mask_filters_raycast_and_shapecast_cleanly() {
        let mut pw = PhysicsWorld2d::new([0.0, 0.0]);
        let _wall = pw
            .add_body_ex(
                BodySpec2d {
                    kind: BodyKind2d::Static,
                    pos: [3.0, 0.0],
                    shape: ColliderShape2d::Box {
                        half_extents: [0.5, 1.0],
                    },
                    is_sensor: false,
                    base_elevation: 0.0,
                    height: 0.0,
                    tag: "wall".into(),
                },
                CollisionLayerMask {
                    layer: 0b0001,
                    mask: 0xFFFF,
                },
                false,
            )
            .unwrap();
        let enemy = pw
            .add_body_ex(
                BodySpec2d {
                    kind: BodyKind2d::Static,
                    pos: [6.0, 0.0],
                    shape: ColliderShape2d::Circle { radius: 0.5 },
                    is_sensor: false,
                    base_elevation: 0.0,
                    height: 0.0,
                    tag: "enemy".into(),
                },
                CollisionLayerMask {
                    layer: 0b0010,
                    mask: 0xFFFF,
                },
                false,
            )
            .unwrap();

        // Layer 0b0010 ignores wall (0b0001) and hits enemy
        let r = pw
            .raycast_masked([0.0, 0.0], [1.0, 0.0], 10.0, 0b0010, None)
            .unwrap();
        assert_eq!(r.body_id, enemy);

        let sc = pw
            .shapecast_circle([0.0, 0.3], [1.0, 0.0], 0.4, 10.0, 0b0010, None)
            .unwrap();
        assert_eq!(sc.body_id, enemy);
    }

    #[test]
    fn ccd_and_joints_step_cleanly() {
        let mut pw = PhysicsWorld2d::new([0.0, 9.8]);
        let anchor = pw
            .add_body_ex(
                BodySpec2d {
                    kind: BodyKind2d::Static,
                    pos: [0.0, 0.0],
                    shape: ColliderShape2d::Circle { radius: 0.2 },
                    is_sensor: false,
                    base_elevation: 0.0,
                    height: 0.0,
                    tag: "anchor".into(),
                },
                CollisionLayerMask::default(),
                false,
            )
            .unwrap();
        let bob = pw
            .add_body_ex(
                BodySpec2d {
                    kind: BodyKind2d::Dynamic,
                    pos: [1.5, 0.0],
                    shape: ColliderShape2d::Circle { radius: 0.25 },
                    is_sensor: false,
                    base_elevation: 0.0,
                    height: 0.0,
                    tag: "bob".into(),
                },
                CollisionLayerMask::default(),
                true,
            )
            .unwrap();
        let _j = pw
            .add_joint(
                anchor,
                bob,
                Joint2dSpec::Spring {
                    rest_length: 1.5,
                    stiffness: 40.0,
                    damping: 2.0,
                    anchor_a: [0.0, 0.0],
                    anchor_b: [0.0, 0.0],
                },
            )
            .unwrap();
        assert_eq!(pw.joint_count(), 1);
        for _ in 0..10 {
            pw.step(1.0 / 60.0);
        }
        let pos = pw.body_pos(bob).unwrap();
        assert!(pos[1] > 0.01, "expected gravity to swing spring bob downward, got {pos:?}");
    }

    #[test]
    fn groove_joint_constrains_along_slot() {
        let mut pw = PhysicsWorld2d::new([0.0, 9.8]);
        let rail = pw
            .add_body(BodySpec2d {
                kind: BodyKind2d::Static,
                pos: [0.0, -1.0],
                shape: ColliderShape2d::Box {
                    half_extents: [0.2, 0.2],
                },
                is_sensor: false,
                base_elevation: 0.0,
                height: 0.0,
                tag: "rail".into(),
            })
            .unwrap();
        let slider = pw
            .add_body(BodySpec2d {
                kind: BodyKind2d::Dynamic,
                pos: [0.0, 0.0],
                shape: ColliderShape2d::Circle { radius: 0.25 },
                is_sensor: false,
                base_elevation: 0.0,
                height: 0.0,
                tag: "slider".into(),
            })
            .unwrap();
        pw.add_joint(
            rail,
            slider,
            Joint2dSpec::Groove {
                anchor_a: [0.0, 0.0],
                groove_start: [0.0, 1.0],
                groove_end: [0.0, 3.0],
            },
        )
        .unwrap();
        for _ in 0..90 {
            pw.step(1.0 / 60.0);
        }
        let pos = pw.body_pos(slider).unwrap();
        assert!(pos[1] > 0.5 && pos[1] <= 2.15, "slider must remain within groove [0..2], got {pos:?}");
        assert!(pos[0].abs() < 0.05, "slider must not drift laterally off groove, got {pos:?}");
    }

    #[test]
    fn concave_polygon_ear_clip_and_collision() {
        // L-shaped concave corner wall centered around (0, 0)
        let l_shape = vec![
            [-2.0, -2.0],
            [2.0, -2.0],
            [2.0, -1.0],
            [-1.0, -1.0],
            [-1.0, 2.0],
            [-2.0, 2.0],
        ];
        let tris = ear_clip_triangulate_2d(&l_shape);
        assert_eq!(tris.len(), 4);

        let mut pw = PhysicsWorld2d::new([0.0, 0.0]);
        let l_wall = pw
            .add_body(BodySpec2d {
                kind: BodyKind2d::Static,
                pos: [0.0, 0.0],
                shape: ColliderShape2d::ConcavePolygon { points: l_shape },
                is_sensor: false,
                base_elevation: 0.0,
                height: 0.0,
                tag: "l_wall".into(),
            })
            .unwrap();
        let probe = pw
            .add_body(BodySpec2d {
                kind: BodyKind2d::Kinematic,
                pos: [0.5, 0.5],
                shape: ColliderShape2d::Circle { radius: 0.25 },
                is_sensor: false,
                base_elevation: 0.0,
                height: 0.0,
                tag: "probe".into(),
            })
            .unwrap();
        // Open interior pocket (0.5, 0.5) -> (0.8, 0.5) should be clear, not blocked by convex hull!
        let clear = pw.cast_body_shape(probe, [0.5, 0.5], [0.5, 0.0], u32::MAX);
        assert!(clear.is_none(), "concave interior pocket should be clear, got {clear:?}");
        // Casting up into horizontal arm (y = -1.0) should hit l_wall!
        let hit = pw
            .cast_body_shape(probe, [0.5, 0.5], [0.0, -3.0], u32::MAX)
            .expect("upward sweep should hit L-shape top arm");
        assert_eq!(hit.body_id, l_wall);
    }

    #[test]
    fn physics_area2d_space_override_and_point_gravity() {
        let mut pw = PhysicsWorld2d::new([0.0, 24.0]);
        pw.add_area(PhysicsArea2dSpec {
            name: "water_zone".into(),
            pos: [5.0, 5.0],
            shape: ColliderShape2d::Box {
                half_extents: [3.0, 3.0],
            },
            priority: 1,
            space_override: SpaceOverrideMode2d::Replace,
            gravity_override: Some([0.0, 4.0]),
            gravity_is_point: false,
            gravity_point_center: [0.0, 0.0],
            gravity_point_strength: 0.0,
            linear_damp_override: Some(0.8),
            audio_bus_override: Some("WaterDamp".into()),
        })
        .unwrap();
        pw.add_area(PhysicsArea2dSpec {
            name: "well_attractor".into(),
            pos: [15.0, 5.0],
            shape: ColliderShape2d::Circle { radius: 4.0 },
            priority: 5,
            space_override: SpaceOverrideMode2d::Replace,
            gravity_override: None,
            gravity_is_point: true,
            gravity_point_center: [15.0, 5.0],
            gravity_point_strength: 12.0,
            linear_damp_override: Some(0.1),
            audio_bus_override: Some("CaveReverb".into()),
        })
        .unwrap();

        let outside = pw.evaluate_space_at([0.0, 0.0], [0.0, 24.0], 0.0);
        assert_eq!(outside.gravity, [0.0, 24.0]);
        assert!(outside.audio_bus.is_none());

        let in_water = pw.evaluate_space_at([4.0, 5.0], [0.0, 24.0], 0.0);
        assert_eq!(in_water.gravity, [0.0, 4.0]);
        assert!((in_water.linear_damp - 0.8).abs() < 1e-5);
        assert_eq!(in_water.audio_bus.as_deref(), Some("WaterDamp"));

        let near_well = pw.evaluate_space_at([13.0, 5.0], [0.0, 24.0], 0.0);
        assert!((near_well.gravity[0] - 12.0).abs() < 1e-4);
        assert!(near_well.gravity[1].abs() < 1e-4);
        assert_eq!(near_well.audio_bus.as_deref(), Some("CaveReverb"));
    }

    #[test]
    fn physics_area2d_overlap_enter_exit_events() {
        let mut pw = PhysicsWorld2d::new([0.0, 0.0]);
        pw.add_area(PhysicsArea2dSpec {
            name: "cave_zone".into(),
            pos: [5.0, 0.0],
            shape: ColliderShape2d::Circle { radius: 2.0 },
            priority: 1,
            space_override: SpaceOverrideMode2d::Replace,
            gravity_override: Some([0.0, 12.0]),
            gravity_is_point: false,
            gravity_point_center: [0.0, 0.0],
            gravity_point_strength: 0.0,
            linear_damp_override: None,
            audio_bus_override: Some("CaveReverb".into()),
        })
        .unwrap();
        let hero = pw
            .add_body(BodySpec2d {
                kind: BodyKind2d::Kinematic,
                pos: [0.0, 0.0],
                shape: ColliderShape2d::Circle { radius: 0.5 },
                is_sensor: false,
                base_elevation: 0.0,
                height: 0.0,
                tag: "hero".into(),
            })
            .unwrap();

        assert!(pw.step_area_overlaps().is_empty());
        pw.set_body_pos(hero, [4.5, 0.0]).unwrap();
        let entered = pw.step_area_overlaps();
        assert_eq!(entered.len(), 1);
        assert!(entered[0].entered);
        assert_eq!(entered[0].area_name, "cave_zone");
        assert_eq!(entered[0].body_id, hero);

        pw.set_body_pos(hero, [12.0, 0.0]).unwrap();
        let exited = pw.step_area_overlaps();
        assert_eq!(exited.len(), 1);
        assert!(!exited[0].entered);
    }
}

fn build_shared_shape(shape: &ColliderShape2d) -> Result<SharedShape, String> {
    match shape {
        ColliderShape2d::Box { half_extents } => {
            if !half_extents[0].is_finite()
                || !half_extents[1].is_finite()
                || half_extents[0] <= 0.0
                || half_extents[1] <= 0.0
            {
                return Err("physics2d: invalid box half_extents".into());
            }
            Ok(SharedShape::cuboid(half_extents[0], half_extents[1]))
        }
        ColliderShape2d::Circle { radius } => {
            if !radius.is_finite() || *radius <= 0.0 {
                return Err("physics2d: invalid circle radius".into());
            }
            Ok(SharedShape::ball(*radius))
        }
        ColliderShape2d::CapsuleY {
            half_height,
            radius,
        } => {
            if !half_height.is_finite()
                || !radius.is_finite()
                || *half_height <= 0.0
                || *radius <= 0.0
            {
                return Err("physics2d: invalid capsule dimensions".into());
            }
            Ok(SharedShape::capsule_y(*half_height, *radius))
        }
        ColliderShape2d::ConvexPolygon { points } => {
            if points.len() < 3 {
                return Err("physics2d: convex polygon requires >= 3 points".into());
            }
            let rpts: Vec<Vector> = points.iter().map(|p| Vector::new(p[0], p[1])).collect();
            SharedShape::convex_hull(&rpts)
                .ok_or_else(|| "physics2d: degenerate convex polygon".to_string())
        }
        ColliderShape2d::ConcavePolygon { points } => build_concave_polygon_shape(points),
    }
}

/// Decomposes an arbitrary simple (possibly concave) 2D polygon into triangles via
/// [`ear_clip_triangulate`], filtering out near-zero-area triangles.
pub fn ear_clip_triangulate_2d(points: &[[f32; 2]]) -> Vec<[[f32; 2]; 3]> {
    let mut cleaned: Vec<[f32; 2]> = Vec::with_capacity(points.len());
    for &p in points {
        if let Some(&prev) = cleaned.last() {
            let dx = p[0] - prev[0];
            let dy = p[1] - prev[1];
            if dx * dx + dy * dy < 1e-8 {
                continue;
            }
        }
        cleaned.push(p);
    }
    if cleaned.len() >= 2 {
        let first = cleaned[0];
        let last = cleaned[cleaned.len() - 1];
        if (first[0] - last[0]).powi(2) + (first[1] - last[1]).powi(2) < 1e-8 {
            cleaned.pop();
        }
    }
    if cleaned.len() < 3 {
        return Vec::new();
    }
    ear_clip_triangulate(&cleaned)
        .into_iter()
        .filter_map(|[i0, i1, i2]| {
            let a = cleaned[i0];
            let b = cleaned[i1];
            let c = cleaned[i2];
            let area2 = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs();
            if area2 > 1e-6 {
                Some([a, b, c])
            } else {
                None
            }
        })
        .collect()
}

fn build_concave_polygon_shape(points: &[[f32; 2]]) -> Result<SharedShape, String> {
    if points.len() < 3 {
        return Err("physics2d: concave polygon requires >= 3 points".into());
    }
    let tris = ear_clip_triangulate_2d(points);
    if !tris.is_empty() {
        let compound: Vec<(Pose, SharedShape)> = tris
            .into_iter()
            .map(|[a, b, c]| {
                (
                    Pose::identity(),
                    SharedShape::triangle(
                        Vector::new(a[0], a[1]),
                        Vector::new(b[0], b[1]),
                        Vector::new(c[0], c[1]),
                    ),
                )
            })
            .collect();
        return Ok(SharedShape::compound(compound));
    }
    let rpts: Vec<Vector> = points.iter().map(|p| Vector::new(p[0], p[1])).collect();
    SharedShape::convex_hull(&rpts)
        .ok_or_else(|| "physics2d: degenerate concave polygon".to_string())
}
