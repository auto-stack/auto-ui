//! Native 2D physics, triggers, queries, and 2.5D elevation/jump axis (`rapier2d`).

pub mod elevation;
pub mod world;

pub use elevation::{can_clear_obstacle, project_shadow_scale, ElevationState};
pub use world::{
    BodyId2d, BodyKind2d, BodySpec2d, CharacterMove2d, ColliderShape2d, Physics2dHit,
    PhysicsWorld2d,
};
