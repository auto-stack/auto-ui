use glam::{Quat, Vec3};
use rapier3d::control::{DynamicRayCastVehicleController, WheelTuning};
use rapier3d::prelude::{PhysicsWorld, QueryFilter, Vector};

use crate::core::scene::Transform;

use super::math_bridge::to_physics_vector;
use super::world::positive;
use super::{BodyId, PhysicsError, PhysicsWorldState};

#[derive(Debug, Clone, Copy)]
pub struct WheelSpec {
    pub attachment: Vec3,
    pub radius: f32,
    pub rest_length: f32,
    pub steerable: bool,
    pub driven: bool,
}

#[derive(Debug, Clone)]
pub struct VehicleSpec {
    pub chassis: BodyId,
    pub wheels: [WheelSpec; 4],
    pub suspension_stiffness: f32,
    pub suspension_damping: f32,
    pub suspension_travel: f32,
    pub max_steer_deg: f32,
    pub max_engine_force: f32,
    pub max_brake_force: f32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct VehicleInput {
    pub throttle: f32,
    pub steer: f32,
    pub brake: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelState {
    pub transform: Transform,
    pub grounded: bool,
    pub suspension_length: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VehicleState {
    pub speed: f32,
    pub wheels: [WheelState; 4],
}

#[derive(Clone)]
pub(super) struct Vehicle {
    spec: VehicleSpec,
    controller: DynamicRayCastVehicleController,
    input: VehicleInput,
    stepped: bool,
}

impl PhysicsWorldState {
    pub fn add_vehicle(&mut self, spec: &VehicleSpec) -> Result<(), PhysicsError> {
        let handle = self.handle(&spec.chassis)?;
        if !self.world.bodies[handle].is_dynamic() || self.vehicles.contains_key(&spec.chassis) {
            return Err(PhysicsError(
                "physics.vehicle: expected an unbound dynamic chassis".into(),
            ));
        }
        if !positive(spec.suspension_stiffness)
            || !positive(spec.suspension_damping)
            || !positive(spec.suspension_travel)
            || !(0.0..90.0).contains(&spec.max_steer_deg)
            || !positive(spec.max_engine_force)
            || !positive(spec.max_brake_force)
            || !spec.wheels.iter().any(|wheel| wheel.driven)
            || !spec.wheels.iter().any(|wheel| wheel.steerable)
            || spec.wheels.iter().any(|wheel| {
                !wheel.attachment.is_finite()
                    || !positive(wheel.radius)
                    || !positive(wheel.rest_length)
                    || spec.suspension_travel > wheel.rest_length
            })
        {
            return Err(PhysicsError(
                "physics.vehicle: invalid wheel geometry, suspension or drive limits".into(),
            ));
        }
        let tuning = WheelTuning {
            suspension_stiffness: spec.suspension_stiffness,
            suspension_compression: spec.suspension_damping,
            suspension_damping: spec.suspension_damping,
            max_suspension_travel: spec.suspension_travel,
            ..WheelTuning::default()
        };
        let mut controller = DynamicRayCastVehicleController::new(handle);
        controller.index_forward_axis = 2;
        for wheel in &spec.wheels {
            // +Y crossed with -X is +Z in Rapier's tire traction calculation.
            controller.add_wheel(
                to_physics_vector(wheel.attachment),
                Vector::NEG_Y,
                Vector::NEG_X,
                wheel.rest_length,
                wheel.radius,
                &tuning,
            );
        }
        self.vehicles.insert(
            spec.chassis.clone(),
            Vehicle {
                spec: spec.clone(),
                controller,
                input: VehicleInput::default(),
                stepped: false,
            },
        );
        Ok(())
    }

    pub fn vehicle_drive(&mut self, id: &BodyId, input: VehicleInput) -> Result<(), PhysicsError> {
        if !(-1.0..=1.0).contains(&input.throttle)
            || !(-1.0..=1.0).contains(&input.steer)
            || !(0.0..=1.0).contains(&input.brake)
        {
            return Err(PhysicsError(
                "physics.vehicle: input outside drive range".into(),
            ));
        }
        let vehicle = self.vehicles.get_mut(id).ok_or_else(|| {
            PhysicsError(format!("physics.vehicle: unknown controller for {id:?}"))
        })?;
        vehicle.input = input;
        Ok(())
    }

    pub fn vehicle_state(&self, id: &BodyId) -> Option<VehicleState> {
        let vehicle = self.vehicles.get(id)?;
        let chassis = self.state(id)?.transform;
        Some(vehicle.state(chassis))
    }
}

impl Vehicle {
    pub(super) fn step(
        &mut self,
        world: &mut PhysicsWorld,
        query_preview: Option<&mut PhysicsWorld>,
        dt: f32,
    ) {
        for (wheel, spec) in self
            .controller
            .wheels_mut()
            .iter_mut()
            .zip(&self.spec.wheels)
        {
            wheel.engine_force = if spec.driven {
                self.input.throttle * self.spec.max_engine_force
            } else {
                0.0
            };
            wheel.steering = if spec.steerable {
                self.input.steer * self.spec.max_steer_deg.to_radians()
            } else {
                0.0
            };
            wheel.brake = self.input.brake * self.spec.max_brake_force * dt;
        }

        let (broad, narrow, colliders) = match query_preview {
            Some(preview) => (
                &preview.broad_phase,
                &preview.narrow_phase,
                &mut preview.colliders,
            ),
            None => (
                &world.broad_phase,
                &world.narrow_phase,
                &mut world.colliders,
            ),
        };
        let filter = QueryFilter::default()
            .exclude_sensors()
            .exclude_rigid_body(self.controller.chassis);
        let query = broad.as_query_pipeline_mut(
            narrow.query_dispatcher(),
            &mut world.bodies,
            colliders,
            filter,
        );
        self.controller.update_vehicle(dt, query);
        self.stepped = true;
    }

    fn state(&self, chassis: Transform) -> VehicleState {
        let wheels = std::array::from_fn(|index| {
            let wheel = &self.controller.wheels()[index];
            let spec = self.spec.wheels[index];
            let contact = wheel.raycast_info();
            let suspension_length = if self.stepped {
                contact.suspension_length
            } else {
                spec.rest_length
            };
            WheelState {
                transform: Transform {
                    translation: chassis.translation
                        + chassis.rotation * (spec.attachment - Vec3::Y * suspension_length),
                    rotation: (chassis.rotation
                        * Quat::from_rotation_y(wheel.steering)
                        * Quat::from_rotation_x(-wheel.rotation))
                    .normalize(),
                    scale: Vec3::ONE,
                },
                grounded: contact.is_in_contact,
                suspension_length,
            }
        });
        VehicleState {
            speed: self.controller.current_vehicle_speed,
            wheels,
        }
    }
}
