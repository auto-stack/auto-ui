//! Unified `rapier2d` world supporting sliding character motion, 2.5D elevation
//! clearance filtering, AutoBump colliders, sensors, and ray/overlap queries.

use std::collections::HashMap;

use rapier2d::control::{CharacterLength, KinematicCharacterController};
use rapier2d::math::{Pose, Vector};
use rapier2d::prelude::{
    ColliderBuilder, ColliderHandle, PhysicsWorld, QueryFilter, Ray, RigidBodyBuilder,
    RigidBodyHandle, SharedShape,
};

use crate::render2d::autobump::BumpShape;

use super::elevation::can_clear_obstacle;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BodyId2d(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyKind2d {
    Static,
    Dynamic,
    Kinematic,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ColliderShape2d {
    Box { half_extents: [f32; 2] },
    Circle { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    ConvexPolygon { points: Vec<[f32; 2]> },
}

#[derive(Clone, Debug)]
pub struct BodySpec2d {
    pub kind: BodyKind2d,
    pub pos: [f32; 2],
    pub shape: ColliderShape2d,
    pub is_sensor: bool,
    pub base_elevation: f32,
    pub height: f32,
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

#[derive(Clone, Debug)]
struct BodyRecord {
    rb: RigidBodyHandle,
    collider: ColliderHandle,
    shape: SharedShape,
    is_sensor: bool,
    base_elevation: f32,
    height: f32,
    tag: String,
}

pub struct PhysicsWorld2d {
    world: PhysicsWorld,
    next_id: u32,
    bodies: HashMap<BodyId2d, BodyRecord>,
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
            bodies: HashMap::new(),
            by_collider: HashMap::new(),
            dirty_queries: true,
        }
    }

    pub fn add_body(&mut self, spec: BodySpec2d) -> Result<BodyId2d, String> {
        if !spec.pos[0].is_finite() || !spec.pos[1].is_finite() {
            return Err("physics2d: non-finite body position".into());
        }
        let shared = build_shared_shape(&spec.shape)?;
        let rb_builder = match spec.kind {
            BodyKind2d::Static => RigidBodyBuilder::fixed(),
            BodyKind2d::Dynamic => RigidBodyBuilder::dynamic(),
            BodyKind2d::Kinematic => RigidBodyBuilder::kinematic_position_based(),
        };
        let rb = self
            .world
            .insert_body(rb_builder.pose(Pose::translation(spec.pos[0], spec.pos[1])));
        let collider = self.world.insert_collider(
            ColliderBuilder::new(shared.clone()).sensor(spec.is_sensor),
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
                tag: spec.tag,
            },
        );
        self.dirty_queries = true;
        Ok(id)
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

    pub fn collider_count(&self) -> usize {
        self.bodies.len()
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
    }
}
