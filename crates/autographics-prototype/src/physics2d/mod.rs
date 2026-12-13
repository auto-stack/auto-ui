//! Native 2D physics, triggers, queries, platformer controller, and 2.5D elevation axis (`rapier2d`).

pub mod elevation;
pub mod platformer;
pub mod world;

pub use elevation::{can_clear_obstacle, project_shadow_scale, ElevationState};
pub use platformer::{
    MovingPlatform2d, OneWayPlatform2d, PlatformerBody2d, PlatformerConfig, SlopeSurface2d,
};
pub use world::{
    BodyId2d, BodyKind2d, BodySpec2d, CharacterMove2d, ColliderShape2d, CollisionLayerMask,
    Joint2dId, Joint2dSpec, Physics2dHit, PhysicsWorld2d,
};
