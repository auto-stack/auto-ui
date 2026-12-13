//! Native 3D physics without a renderer or language runtime dependency.

mod character;
mod math_bridge;
mod queries;
mod vehicle;
mod world;

pub use character::{CharacterSpec, CharacterState};
pub use queries::{PhysicsHit, SweepShape};
pub use vehicle::{
    arcade_gear_curve, arcade_gear_curve_scaled, VehicleHandling, VehicleInput, VehicleSpec,
    VehicleState, WheelSpec, WheelState,
};
pub use world::{
    BodyId, BodyKind, BodySpec, BodyState, ColliderShape, ColliderSpec, PhysicsError, PhysicsEvent,
    PhysicsEventKind, PhysicsStep, PhysicsWorldState, WorldConfig,
};
