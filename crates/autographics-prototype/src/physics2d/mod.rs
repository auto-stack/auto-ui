//! Native 2D physics, triggers, queries, platformer controller, unified CharacterBody2d, and 2.5D elevation axis (`rapier2d`).

pub mod character;
pub mod elevation;
pub mod platformer;
pub mod world;

pub use character::{
    CharacterBody2d, CharacterBody2dConfig, FixedStepInterpolator2d, MotionMode2d,
    PlatformOnLeave2d, SlideCollision2d,
};
pub use elevation::{can_clear_obstacle, project_shadow_scale, ElevationState};
pub use platformer::{
    MovingPlatform2d, OneWayPlatform2d, PlatformerBody2d, PlatformerConfig, SlopeSurface2d,
};
pub use world::{
    ear_clip_triangulate_2d, AreaOverlapEvent2d, BodyId2d, BodyKind2d, BodySpec2d,
    CharacterMove2d, ColliderShape2d, CollisionLayerMask, EffectiveSpace2d, Joint2dId,
    Joint2dSpec, Physics2dHit, PhysicsArea2dId, PhysicsArea2dSpec, PhysicsWorld2d,
    SpaceOverrideMode2d,
};
