use glam::Vec3;
use rapier3d::math::Pose;
use rapier3d::parry::query::ShapeCastOptions;
use rapier3d::prelude::{QueryFilter, Ray, SharedShape};

use super::math_bridge::{from_physics_vector, to_physics_vector};
use super::world::{positive, BodyId, PhysicsError, PhysicsWorldState};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SweepShape {
    Sphere { radius: f32 },
    Capsule { radius: f32, half_height: f32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhysicsHit {
    pub body: BodyId,
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f32,
}

impl PhysicsWorldState {
    pub fn raycast(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        include_sensors: bool,
    ) -> Result<Option<PhysicsHit>, PhysicsError> {
        let direction = checked_direction(origin, direction, max_distance)?;
        let ray = Ray::new(to_physics_vector(origin), to_physics_vector(direction));
        let hit = self.with_query_world(|world| {
            world.cast_ray_and_get_normal(&ray, max_distance, true, query_filter(include_sensors))
        });
        Ok(hit.and_then(|(collider, hit)| {
            Some(PhysicsHit {
                body: self.body_for_collider(collider)?.clone(),
                point: origin + direction * hit.time_of_impact,
                normal: from_physics_vector(hit.normal),
                distance: hit.time_of_impact,
            })
        }))
    }

    pub fn shapecast(
        &self,
        shape: SweepShape,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        include_sensors: bool,
    ) -> Result<Option<PhysicsHit>, PhysicsError> {
        let direction = checked_direction(origin, direction, max_distance)?;
        let shape = match shape {
            SweepShape::Sphere { radius } if positive(radius) => SharedShape::ball(radius),
            SweepShape::Capsule {
                radius,
                half_height,
            } if positive(radius) && positive(half_height) => {
                SharedShape::capsule_y(half_height, radius)
            }
            _ => {
                return Err(PhysicsError(
                    "physics.shapecast: invalid shape dimensions".into(),
                ))
            }
        };
        let hit = self.with_query_world(|world| {
            world.cast_shape(
                &Pose::translation(origin.x, origin.y, origin.z),
                to_physics_vector(direction),
                shape.as_ref(),
                ShapeCastOptions::with_max_time_of_impact(max_distance),
                query_filter(include_sensors),
            )
        });
        Ok(hit.and_then(|(collider, hit)| {
            Some(PhysicsHit {
                body: self.body_for_collider(collider)?.clone(),
                point: from_physics_vector(hit.witness1),
                normal: from_physics_vector(hit.normal1),
                distance: hit.time_of_impact,
            })
        }))
    }
}

fn checked_direction(
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
) -> Result<Vec3, PhysicsError> {
    if !origin.is_finite() || !positive(max_distance) {
        return Err(PhysicsError(
            "physics.query: invalid origin or distance".into(),
        ));
    }
    direction
        .try_normalize()
        .ok_or_else(|| PhysicsError("physics.query: expected a finite nonzero direction".into()))
}

fn query_filter(include_sensors: bool) -> QueryFilter<'static> {
    if include_sensors {
        QueryFilter::default()
    } else {
        QueryFilter::default().exclude_sensors()
    }
}
