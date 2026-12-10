//! Native 3D physics without a renderer or language runtime dependency.

mod math_bridge;
mod queries;
mod world;

pub use queries::{PhysicsHit, SweepShape};
pub use world::{
    BodyId, BodyKind, BodySpec, BodyState, ColliderShape, ColliderSpec, PhysicsError, PhysicsEvent,
    PhysicsEventKind, PhysicsStep, PhysicsWorldState, WorldConfig,
};
