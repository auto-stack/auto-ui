use glam::{EulerRot, Quat, Vec3};
use rapier3d::control::{DynamicRayCastVehicleController, WheelTuning};
use rapier3d::prelude::{PhysicsWorld, QueryFilter, Vector};

use crate::core::scene::Transform;

use super::math_bridge::{from_physics_vector, to_physics_vector};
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
    pub handbrake: bool,
    pub boost: f32,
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
    pub lateral_speed: f32,
    pub drift_ratio: f32,
    pub grounded_wheels: u8,
    pub position: Vec3,
    pub yaw: f32,
    pub wheels: [WheelState; 4],
}

/// Tunable arcade vehicle handling parameters applied at runtime via `set_vehicle_handling`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VehicleHandling {
    pub cruise_speed: f32,
    pub top_speed: f32,
    pub boost_speed: f32,
    pub aero_limit: f32,
    pub accel_mult: f32,
    pub brake_mult: f32,
    pub steer_gain: f32,
    pub lat_accel: f32,
    pub min_yaw_rate: f32,
    pub max_yaw_rate: f32,
    pub yaw_gain: f32,
    pub carve_rate: f32,
    pub high_speed_steer_scale: f32,
    pub downforce: f32,
    pub roll_gain: f32,
    pub roll_damp: f32,
    pub upright_threshold: f32,
}

impl VehicleHandling {
    /// Legacy F1.7 GT handling constants preserved as the default baseline.
    pub const LEGACY: Self = Self {
        cruise_speed: 42.5,
        top_speed: 46.0,
        boost_speed: 49.0,
        aero_limit: 51.0,
        accel_mult: 1.0,
        brake_mult: 1.0,
        steer_gain: 2.75,
        lat_accel: 0.0,
        min_yaw_rate: 0.88,
        max_yaw_rate: 1.80,
        yaw_gain: 0.85,
        carve_rate: 8.5,
        high_speed_steer_scale: 1.0,
        downforce: 0.14,
        roll_gain: 12.0,
        roll_damp: 3.2,
        upright_threshold: 0.85,
    };

    /// Softer, progressive high-speed arcade GT handling that avoids over-rotation and rollovers.
    pub fn arcade_gt() -> Self {
        Self {
            steer_gain: 1.35,
            lat_accel: 30.0,
            min_yaw_rate: 0.42,
            max_yaw_rate: 1.55,
            yaw_gain: 0.70,
            carve_rate: 7.0,
            high_speed_steer_scale: 0.45,
            downforce: 0.18,
            roll_gain: 14.0,
            roll_damp: 3.8,
            upright_threshold: 0.88,
            ..Self::LEGACY
        }
    }

    pub fn validate(&self) -> Result<(), PhysicsError> {
        let fields = [
            self.cruise_speed,
            self.top_speed,
            self.boost_speed,
            self.aero_limit,
            self.accel_mult,
            self.brake_mult,
            self.steer_gain,
            self.lat_accel,
            self.min_yaw_rate,
            self.max_yaw_rate,
            self.yaw_gain,
            self.carve_rate,
            self.high_speed_steer_scale,
            self.downforce,
            self.roll_gain,
            self.roll_damp,
            self.upright_threshold,
        ];
        if fields.iter().any(|v| !v.is_finite())
            || self.cruise_speed <= 0.0
            || self.top_speed <= self.cruise_speed
            || self.boost_speed < self.top_speed
            || self.aero_limit < self.boost_speed
            || self.accel_mult <= 0.0
            || self.brake_mult <= 0.0
            || self.steer_gain <= 0.0
            || self.lat_accel < 0.0
            || self.min_yaw_rate <= 0.0
            || self.max_yaw_rate < self.min_yaw_rate
            || self.yaw_gain < 0.0
            || self.carve_rate < 0.0
            || !(0.0..=1.0).contains(&self.high_speed_steer_scale)
            || self.high_speed_steer_scale <= 0.0
            || self.downforce < 0.0
            || self.roll_gain < 0.0
            || self.roll_damp < 0.0
            || !(0.0..=1.0).contains(&self.upright_threshold)
            || self.upright_threshold <= 0.0
        {
            return Err(PhysicsError(
                "physics.vehicle: invalid VehicleHandling parameters".into(),
            ));
        }
        Ok(())
    }
}

impl Default for VehicleHandling {
    fn default() -> Self {
        Self::LEGACY
    }
}

#[derive(Clone)]
pub(super) struct Vehicle {
    spec: VehicleSpec,
    handling: VehicleHandling,
    controller: DynamicRayCastVehicleController,
    input: VehicleInput,
    stepped: bool,
    last_lateral_speed: f32,
    last_drift_ratio: f32,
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
                handling: VehicleHandling::LEGACY,
                controller,
                input: VehicleInput::default(),
                stepped: false,
                last_lateral_speed: 0.0,
                last_drift_ratio: 0.0,
            },
        );
        Ok(())
    }

    /// Update runtime handling parameters on an existing vehicle chassis.
    pub fn set_vehicle_handling(
        &mut self,
        id: &BodyId,
        handling: VehicleHandling,
    ) -> Result<(), PhysicsError> {
        handling.validate()?;
        let vehicle = self.vehicles.get_mut(id).ok_or_else(|| {
            PhysicsError(format!("physics.vehicle: unknown controller for {id:?}"))
        })?;
        vehicle.handling = handling;
        Ok(())
    }

    pub fn vehicle_handling(&self, id: &BodyId) -> Option<VehicleHandling> {
        self.vehicles.get(id).map(|v| v.handling)
    }

    pub fn vehicle_drive(&mut self, id: &BodyId, input: VehicleInput) -> Result<(), PhysicsError> {
        if !(-1.0..=1.0).contains(&input.throttle)
            || !(-1.0..=1.0).contains(&input.steer)
            || !(0.0..=1.0).contains(&input.brake)
            || !(0.0..=1.0).contains(&input.boost)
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

    /// Update throttle/steer/brake from basic command sources without discarding
    /// interactive drift or boost state already staged for the current frame.
    pub fn vehicle_drive_basic(
        &mut self,
        id: &BodyId,
        throttle: f32,
        steer: f32,
        brake: f32,
    ) -> Result<(), PhysicsError> {
        let existing = self.vehicles.get(id).map(|v| v.input).unwrap_or_default();
        self.vehicle_drive(
            id,
            VehicleInput {
                throttle,
                steer,
                brake,
                handbrake: existing.handbrake,
                boost: existing.boost,
            },
        )
    }

    /// Stage interactive drift handbrake and nitro boost inputs for the chassis.
    pub fn set_vehicle_assist(
        &mut self,
        id: &BodyId,
        handbrake: bool,
        boost: f32,
    ) -> Result<(), PhysicsError> {
        if !(0.0..=1.0).contains(&boost) {
            return Err(PhysicsError(
                "physics.vehicle: boost outside [0, 1] range".into(),
            ));
        }
        let vehicle = self.vehicles.get_mut(id).ok_or_else(|| {
            PhysicsError(format!("physics.vehicle: unknown controller for {id:?}"))
        })?;
        vehicle.input.handbrake = handbrake;
        vehicle.input.boost = boost;
        Ok(())
    }

    /// Reset a vehicle chassis to a safe pose with zero velocity and cleared controls.
    pub fn reset_vehicle(
        &mut self,
        id: &BodyId,
        position: Vec3,
        yaw: f32,
    ) -> Result<(), PhysicsError> {
        if !position.is_finite() || !yaw.is_finite() {
            return Err(PhysicsError(
                "physics.vehicle: reset pose must be finite".into(),
            ));
        }
        let handle = self.handle(id)?;
        let scale = self
            .state(id)
            .map(|state| state.transform.scale)
            .unwrap_or(Vec3::ONE);
        let transform = Transform {
            translation: position,
            rotation: Quat::from_rotation_y(yaw),
            scale,
        };
        self.teleport(id, transform)?;
        self.set_linear_velocity(id, Vec3::ZERO)?;
        self.world.bodies[handle].set_angvel(Vector::ZERO, true);
        let vehicle = self.vehicles.get_mut(id).ok_or_else(|| {
            PhysicsError(format!("physics.vehicle: unknown controller for {id:?}"))
        })?;
        vehicle.input = VehicleInput::default();
        vehicle.last_lateral_speed = 0.0;
        vehicle.last_drift_ratio = 0.0;
        for wheel in vehicle.controller.wheels_mut() {
            wheel.engine_force = 0.0;
            wheel.steering = 0.0;
            wheel.brake = 0.0;
        }
        Ok(())
    }

    pub fn vehicle_state(&self, id: &BodyId) -> Option<VehicleState> {
        let vehicle = self.vehicles.get(id)?;
        let chassis = self.state(id)?.transform;
        Some(vehicle.state(chassis))
    }
}

/// Maps forward vehicle speed (m/s) to a 5-gear arcade transmission state
/// `(gear: 1..=5, rpm_norm: 0.0..=1.0, torque_mult)` scaled to `top_speed`.
pub fn arcade_gear_curve_scaled(speed_mps: f32, top_speed: f32) -> (u8, f32, f32) {
    let scale = 46.0 / top_speed.max(1.0); // == 1.0 exactly at the default GT top speed
    let v = (speed_mps * scale).abs();
    let (gear, rpm, base) = if v < 10.56 {
        (1, 0.12 + 0.88 * (v / 10.56), 1.40)
    } else if v < 20.0 {
        (2, 0.26 + 0.74 * ((v - 10.56) / (20.0 - 10.56)), 1.22)
    } else if v < 29.44 {
        (3, 0.28 + 0.72 * ((v - 20.0) / (29.44 - 20.0)), 1.08)
    } else if v < 38.33 {
        (4, 0.30 + 0.70 * ((v - 29.44) / (38.33 - 29.44)), 0.96)
    } else {
        (
            5,
            (0.32 + 0.68 * ((v - 38.33) / 14.0)).clamp(0.32, 1.0),
            0.86,
        )
    };
    let rpm_clamped = rpm.clamp(0.0, 1.0);
    let shape = if rpm_clamped > 0.94 {
        0.88
    } else {
        0.94 + 0.11 * (1.0 - ((rpm_clamped - 0.55) / 0.45).abs()).max(0.0)
    };
    (gear, rpm_clamped, base * shape)
}

/// Maps forward vehicle speed (m/s) at the default `46.0 m/s` GT top speed to
/// `(gear: 1..=5, rpm_norm: 0.0..=1.0, torque_mult)`.
pub fn arcade_gear_curve(speed_mps: f32) -> (u8, f32, f32) {
    arcade_gear_curve_scaled(speed_mps, 46.0)
}

impl Vehicle {
    pub(super) fn step(
        &mut self,
        world: &mut PhysicsWorld,
        query_preview: Option<&mut PhysicsWorld>,
        dt: f32,
    ) {
        let handbrake = self.input.handbrake;
        let boost = self.input.boost;
        let default_tuning = WheelTuning::default();

        let current_forward_speed = world
            .bodies
            .get(self.controller.chassis)
            .map(|body| {
                let rot = Quat::from_array(body.rotation().to_array());
                from_physics_vector(body.linvel()).dot(rot * Vec3::Z)
            })
            .unwrap_or(self.controller.current_vehicle_speed);

        let handling = self.handling;
        let cruise = handling.cruise_speed;
        let top = handling.top_speed;
        let speed_span = (top - cruise).max(0.1);
        let forward_limit_scale =
            if self.input.throttle > 0.0 && boost <= 0.0 && current_forward_speed > cruise {
                ((top - current_forward_speed) / speed_span).clamp(0.0, 1.0)
            } else if self.input.throttle < 0.0 && current_forward_speed < -13.0 {
                ((current_forward_speed + 15.0) / 2.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
        let is_gt_powertrain = self.spec.max_engine_force >= 400.0;
        let (_, _, gear_torque_mult) = arcade_gear_curve_scaled(current_forward_speed, top);
        let throttle_scale = if is_gt_powertrain && self.input.throttle > 0.0 {
            gear_torque_mult
        } else {
            1.0
        };
        let accel_mult = if self.input.throttle > 0.0 {
            handling.accel_mult
        } else {
            1.0
        };
        let lat_num = if handling.lat_accel > 0.0 {
            handling.lat_accel
        } else {
            42.0
        };
        let max_yaw_at_speed = (lat_num / current_forward_speed.abs().max(15.0))
            .clamp(handling.min_yaw_rate, handling.max_yaw_rate);
        let wheel_speed_scale = if handling.high_speed_steer_scale < 1.0 {
            let denom = (cruise - 10.0).max(1.0);
            let t = ((current_forward_speed.abs() - 10.0) / denom).clamp(0.0, 1.0);
            1.0 + (handling.high_speed_steer_scale - 1.0) * t
        } else {
            1.0
        };
        let base_max_steer_rad = self.spec.max_steer_deg.to_radians() * wheel_speed_scale;
        let effective_max_steer_rad = if handling.lat_accel > 0.0 && current_forward_speed.abs() > 10.0 {
            let approx_wheelbase = 2.64_f32;
            let lat_cap_rad =
                (approx_wheelbase * max_yaw_at_speed / current_forward_speed.abs()).atan() * 1.25;
            base_max_steer_rad.min(lat_cap_rad.max(0.03))
        } else {
            base_max_steer_rad
        };

        for (wheel, spec) in self
            .controller
            .wheels_mut()
            .iter_mut()
            .zip(&self.spec.wheels)
        {
            if is_gt_powertrain {
                if handbrake {
                    wheel.friction_slip = if spec.steerable { 6.5 } else { 2.8 };
                    wheel.side_friction_stiffness = if spec.steerable { 0.90 } else { 0.45 };
                } else {
                    // Keep contact-patch side stiffness moderate so tires don't trip/flip the chassis;
                    // high-speed carving grip is applied cleanly through COM in arcade_carve below.
                    wheel.friction_slip = 6.0;
                    wheel.side_friction_stiffness = 0.85;
                }
            } else if handbrake {
                wheel.friction_slip = if spec.steerable { 9.0 } else { 3.8 };
                wheel.side_friction_stiffness = if spec.steerable { 0.95 } else { 0.52 };
            } else {
                wheel.friction_slip = default_tuning.friction_slip;
                wheel.side_friction_stiffness = default_tuning.side_friction_stiffness;
            }
            let base_force = if spec.driven {
                self.input.throttle
                    * self.spec.max_engine_force
                    * throttle_scale
                    * forward_limit_scale
                    * accel_mult
                    + boost * self.spec.max_engine_force * 0.95 * handling.accel_mult
            } else {
                0.0
            };
            wheel.engine_force = base_force;
            let steer_scale = if handbrake { 1.15 } else { 1.0 };
            wheel.steering = if spec.steerable {
                (self.input.steer * steer_scale).clamp(-1.0, 1.0) * effective_max_steer_rad
            } else {
                0.0
            };
            wheel.brake = if handbrake && !spec.steerable && self.input.brake <= 0.0 {
                0.04 * self.spec.max_brake_force * handling.brake_mult * dt
            } else {
                self.input.brake * self.spec.max_brake_force * handling.brake_mult * dt
            };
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

        let mut grounded_count = 0usize;
        let mut road_normal_sum = Vec3::ZERO;
        for wheel in self.controller.wheels() {
            let contact = wheel.raycast_info();
            if contact.is_in_contact {
                grounded_count += 1;
                road_normal_sum += from_physics_vector(contact.contact_normal_ws);
            }
        }
        let road_up = if road_normal_sum.length_squared() > 1e-4 {
            let n = road_normal_sum.normalize();
            if n.y >= 0.65 { n } else { Vec3::Y }
        } else {
            Vec3::Y
        };
        if let Some(body) = world.bodies.get_mut(self.controller.chassis) {
            let rot = Quat::from_array(body.rotation().to_array());
            let linvel = from_physics_vector(body.linvel());
            let angvel = from_physics_vector(body.angvel());
            let forward = rot * Vec3::Z;
            let right = rot * Vec3::X;
            let up = rot * Vec3::Y;
            let forward_speed = linvel.dot(forward);
            let lateral_speed = linvel.dot(right);
            self.last_lateral_speed = lateral_speed;
            self.last_drift_ratio = if grounded_count >= 2 && forward_speed.abs() > 2.5 {
                let raw = (lateral_speed.abs() / forward_speed.abs().max(4.0)).clamp(0.0, 1.0);
                if handbrake {
                    raw.max((self.input.steer.abs() * 0.72).min(0.78))
                } else if raw > 0.16 {
                    raw
                } else {
                    0.0
                }
            } else {
                0.0
            };

            let mass = body.mass().max(1.0);
            if boost > 0.0 && grounded_count >= 2 && forward_speed < handling.boost_speed {
                let boost_impulse = forward * (boost * 9.5 * handling.accel_mult * dt * mass);
                body.apply_impulse(to_physics_vector(boost_impulse), true);
            }
            if is_gt_powertrain && forward_speed > handling.aero_limit {
                let aero_drag =
                    -forward * ((forward_speed - handling.aero_limit) * 1.8 * dt * mass);
                body.apply_impulse(to_physics_vector(aero_drag), true);
            }
            if is_gt_powertrain && !handbrake && grounded_count >= 2 && forward_speed > 5.0 {
                // Arcade carving grip: damp excess sideways slide and convert into clean cornering drive.
                let lateral_cancel = lateral_speed * (handling.carve_rate * dt).min(0.75);
                let mut carve_impulse = -right * (lateral_cancel * mass);
                if self.input.steer.abs() > 0.05 && forward_speed < handling.top_speed - 2.0 {
                    carve_impulse += forward * (lateral_cancel.abs() * 0.55 * mass);
                }
                body.apply_impulse(to_physics_vector(carve_impulse), true);

                if self.input.steer.abs() > 0.03 && forward_speed > 4.0 {
                    let max_yaw = (lat_num / forward_speed.max(15.0))
                        .clamp(handling.min_yaw_rate, handling.max_yaw_rate);
                    let steer_cmd = (self.input.steer * handling.steer_gain).clamp(-1.0, 1.0);
                    let target_yaw_rate = steer_cmd * max_yaw;
                    let cur_yaw_rate = angvel.dot(up);
                    let excess_yaw = handling.lat_accel > 0.0
                        && cur_yaw_rate.signum() == target_yaw_rate.signum()
                        && cur_yaw_rate.abs() > target_yaw_rate.abs();
                    let gain = if excess_yaw {
                        handling.yaw_gain * 3.5
                    } else {
                        handling.yaw_gain
                    };
                    let yaw_impulse = up
                        * ((target_yaw_rate - cur_yaw_rate).clamp(-2.8, 2.8) * mass * gain * dt);
                    body.apply_torque_impulse(to_physics_vector(yaw_impulse), true);
                }
            }
            if handbrake && grounded_count >= 3 && forward_speed > 3.5 {
                let yaw_assist = self.input.steer * 0.16 * mass * dt;
                body.apply_torque_impulse(to_physics_vector(Vec3::Y * yaw_assist), true);
            } else if !handbrake
                && self.input.steer.abs() < 0.08
                && grounded_count >= 2
                && forward_speed > 4.0
            {
                let yaw_damp = -up * (angvel.dot(up) * mass * 1.4 * dt);
                body.apply_torque_impulse(to_physics_vector(yaw_damp), true);
            }
            if grounded_count >= 2 && forward_speed > 10.0 && up.y > 0.65 {
                let downforce_coeff = if is_gt_powertrain {
                    handling.downforce
                } else {
                    0.28
                };
                let downforce = (forward_speed - 10.0).min(40.0) * downforce_coeff * mass * dt;
                body.apply_impulse(to_physics_vector(-up * downforce), true);
            }
            // Always-on anti-rollover stabilizer (bank-aware via road_up) + emergency self-righting.
            if grounded_count >= 1 || up.y < 0.78 {
                let roll_err = right.dot(road_up);
                let roll_vel = angvel.dot(forward);
                let (roll_gain, roll_damp) = if is_gt_powertrain {
                    (handling.roll_gain, handling.roll_damp)
                } else {
                    (9.5, 1.8)
                };
                let mut stabilize =
                    forward * (-roll_err * mass * roll_gain * dt - roll_vel * mass * roll_damp * dt);
                if grounded_count >= 2 {
                    let pitch_vel = angvel.dot(right);
                    stabilize -= right * (pitch_vel * mass * 0.55 * dt);
                }
                if forward.y.abs() > 0.50 {
                    stabilize += right * (forward.y * mass * 6.0 * dt);
                }
                if is_gt_powertrain && grounded_count >= 1 && linvel.y > 4.5 && forward.y < 0.25 {
                    let launch_clamp = -Vec3::Y * ((linvel.y - 4.5) * 0.35 * mass);
                    body.apply_impulse(to_physics_vector(launch_clamp), true);
                }
                let upright_thresh = if is_gt_powertrain {
                    handling.upright_threshold
                } else {
                    0.70
                };
                let upright_gain = if is_gt_powertrain { 16.0 } else { 14.0 };
                let upright_damp = if is_gt_powertrain { 1.5 } else { 1.2 };
                if up.y < upright_thresh {
                    stabilize +=
                        up.cross(Vec3::Y) * (mass * upright_gain * dt) - angvel * (mass * upright_damp * dt);
                }
                body.apply_torque_impulse(to_physics_vector(stabilize), true);
            }
        }
    }

    fn state(&self, chassis: Transform) -> VehicleState {
        let mut grounded_wheels = 0u8;
        let wheels = std::array::from_fn(|index| {
            let wheel = &self.controller.wheels()[index];
            let spec = self.spec.wheels[index];
            let contact = wheel.raycast_info();
            if contact.is_in_contact {
                grounded_wheels += 1;
            }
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
        let yaw = chassis.rotation.to_euler(EulerRot::YXZ).0;
        VehicleState {
            speed: self.controller.current_vehicle_speed,
            lateral_speed: self.last_lateral_speed,
            drift_ratio: self.last_drift_ratio,
            grounded_wheels,
            position: chassis.translation,
            yaw,
            wheels,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics3d::{
        BodyKind, BodySpec, ColliderShape, ColliderSpec, WorldConfig,
    };

    fn test_world_with_car() -> (PhysicsWorldState, BodyId) {
        let floor = BodySpec {
            id: BodyId { name: "floor".into(), instance: None },
            kind: BodyKind::Fixed,
            transform: Transform { translation: Vec3::new(0.0, -0.5, 0.0), ..Transform::default() },
            linear_velocity: Vec3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.0,
            ccd_enabled: false,
        };
        let floor_col = ColliderSpec {
            body: floor.id.clone(),
            shape: ColliderShape::Box { half_extents: Vec3::new(80.0, 0.5, 80.0) },
            local_transform: Transform::default(),
            density: 1.0,
            friction: 0.9,
            restitution: 0.0,
            mass: None,
            is_sensor: false,
        };
        let chassis = BodySpec {
            id: BodyId { name: "car".into(), instance: None },
            kind: BodyKind::Dynamic,
            transform: Transform { translation: Vec3::new(0.0, 0.86, 0.0), ..Transform::default() },
            linear_velocity: Vec3::ZERO,
            linear_damping: 0.20,
            angular_damping: 1.0,
            ccd_enabled: true,
        };
        let chassis_col = ColliderSpec {
            body: chassis.id.clone(),
            shape: ColliderShape::Box { half_extents: Vec3::new(0.64, 0.23, 1.01) },
            local_transform: Transform::default(),
            density: 1.0,
            friction: 0.54,
            restitution: 0.05,
            mass: Some(82.0),
            is_sensor: false,
        };
        let mut world = PhysicsWorldState::new(
            WorldConfig::default(),
            &[floor, chassis.clone()],
            &[floor_col, chassis_col],
        )
        .unwrap();
        let spec = VehicleSpec {
            chassis: chassis.id.clone(),
            wheels: [
                WheelSpec { attachment: Vec3::new(-0.75, -0.10, 0.90), radius: 0.30, rest_length: 0.45, steerable: true, driven: false },
                WheelSpec { attachment: Vec3::new(0.75, -0.10, 0.90), radius: 0.30, rest_length: 0.45, steerable: true, driven: false },
                WheelSpec { attachment: Vec3::new(-0.75, -0.10, -0.90), radius: 0.30, rest_length: 0.45, steerable: false, driven: true },
                WheelSpec { attachment: Vec3::new(0.75, -0.10, -0.90), radius: 0.30, rest_length: 0.45, steerable: false, driven: true },
            ],
            suspension_stiffness: 22.0,
            suspension_damping: 3.4,
            suspension_travel: 0.25,
            max_steer_deg: 28.0,
            max_engine_force: 240.0,
            max_brake_force: 900.0,
        };
        world.add_vehicle(&spec).unwrap();
        let dt = WorldConfig::default().fixed_dt;
        for _ in 0..30 {
            world.advance(dt).unwrap();
        }
        (world, chassis.id)
    }

    #[test]
    fn drift_boost_and_reset_vehicle_behave_deterministically() {
        let dt = WorldConfig::default().fixed_dt;
        let (mut normal_world, car) = test_world_with_car();
        normal_world
            .vehicle_drive(&car, VehicleInput { throttle: 1.0, ..VehicleInput::default() })
            .unwrap();
        for _ in 0..60 {
            normal_world.advance(dt).unwrap();
        }
        let normal_speed = normal_world.vehicle_state(&car).unwrap().speed;

        let (mut boost_world, car_b) = test_world_with_car();
        boost_world
            .vehicle_drive(
                &car_b,
                VehicleInput {
                    throttle: 1.0,
                    boost: 1.0,
                    ..VehicleInput::default()
                },
            )
            .unwrap();
        for _ in 0..60 {
            boost_world.advance(dt).unwrap();
        }
        let boosted = boost_world.vehicle_state(&car_b).unwrap();
        assert!(boosted.speed > normal_speed * 1.15, "normal={normal_speed}, boosted={}", boosted.speed);

        boost_world
            .set_vehicle_assist(&car_b, true, 0.0)
            .unwrap();
        boost_world
            .vehicle_drive_basic(&car_b, 1.0, 0.75, 0.0)
            .unwrap();
        for _ in 0..30 {
            boost_world.advance(dt).unwrap();
        }
        let drifting = boost_world.vehicle_state(&car_b).unwrap();
        assert!(drifting.drift_ratio > 0.05, "{drifting:?}");
        assert!(drifting.grounded_wheels >= 2, "{drifting:?}");

        let target_pos = Vec3::new(5.0, 1.2, -12.0);
        boost_world.reset_vehicle(&car_b, target_pos, 1.0).unwrap();
        let reset = boost_world.vehicle_state(&car_b).unwrap();
        let body = boost_world.state(&car_b).unwrap();
        assert!((reset.position - target_pos).length() < 0.01);
        assert!(body.linear_velocity.length() < 0.001);
        assert_eq!(reset.drift_ratio, 0.0);
    }

    #[test]
    fn anti_roll_stabilizer_prevents_high_speed_flip() {
        let dt = WorldConfig::default().fixed_dt;
        let (mut world, car) = test_world_with_car();
        world
            .vehicle_drive(&car, VehicleInput { throttle: 1.0, steer: 1.0, ..Default::default() })
            .unwrap();
        for _ in 0..45 {
            world.advance(dt).unwrap();
        }
        let pose = world.state(&car).unwrap().transform;
        let tilted = Transform {
            rotation: Quat::from_rotation_z(0.35) * pose.rotation,
            ..pose
        };
        world.teleport(&car, tilted).unwrap();
        for _ in 0..90 {
            world.advance(dt).unwrap();
        }
        let final_pose = world.state(&car).unwrap().transform;
        let up = final_pose.rotation * Vec3::Y;
        let final_state = world.vehicle_state(&car).unwrap();
        assert!(up.y > 0.88, "car rolled excessively: up.y={}", up.y);
        assert!(final_state.grounded_wheels >= 3, "{final_state:?}");
    }

    #[test]
    fn reverse_drive_reaches_brisk_reverse_speed() {
        let dt = WorldConfig::default().fixed_dt;
        let (mut world, car) = test_world_with_car();
        world
            .vehicle_drive(&car, VehicleInput { throttle: -0.88, steer: 0.0, brake: 0.0, ..Default::default() })
            .unwrap();
        for _ in 0..90 {
            world.advance(dt).unwrap();
        }
        let rev = world.vehicle_state(&car).unwrap();
        assert!(rev.speed < -5.0, "expected brisk reverse speed < -5 m/s, got {}", rev.speed);
    }

    fn test_gt_world_with_car() -> (PhysicsWorldState, BodyId) {
        let floor = BodySpec {
            id: BodyId { name: "floor".into(), instance: None },
            kind: BodyKind::Fixed,
            transform: Transform { translation: Vec3::new(0.0, -0.5, 0.0), ..Transform::default() },
            linear_velocity: Vec3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.0,
            ccd_enabled: false,
        };
        let floor_col = ColliderSpec {
            body: floor.id.clone(),
            shape: ColliderShape::Box { half_extents: Vec3::new(600.0, 0.5, 600.0) },
            local_transform: Transform::default(),
            density: 1.0,
            friction: 0.9,
            restitution: 0.0,
            mass: None,
            is_sensor: false,
        };
        let chassis = BodySpec {
            id: BodyId { name: "car".into(), instance: None },
            kind: BodyKind::Dynamic,
            transform: Transform { translation: Vec3::new(0.0, 0.86, 0.0), ..Transform::default() },
            linear_velocity: Vec3::ZERO,
            linear_damping: 0.11,
            angular_damping: 2.0,
            ccd_enabled: true,
        };
        let chassis_col = ColliderSpec {
            body: chassis.id.clone(),
            shape: ColliderShape::Box { half_extents: Vec3::new(0.90, 0.40, 2.05) },
            local_transform: Transform::default(),
            density: 1.0,
            friction: 0.18,
            restitution: 0.05,
            mass: Some(160.0),
            is_sensor: false,
        };
        let mut world = PhysicsWorldState::new(
            WorldConfig::default(),
            &[floor, chassis.clone()],
            &[floor_col, chassis_col],
        )
        .unwrap();
        let spec = VehicleSpec {
            chassis: chassis.id.clone(),
            wheels: [
                WheelSpec { attachment: Vec3::new(-0.88, -0.05, 1.32), radius: 0.35, rest_length: 0.42, steerable: true, driven: false },
                WheelSpec { attachment: Vec3::new(0.88, -0.05, 1.32), radius: 0.35, rest_length: 0.42, steerable: true, driven: false },
                WheelSpec { attachment: Vec3::new(-0.88, -0.05, -1.32), radius: 0.35, rest_length: 0.42, steerable: false, driven: true },
                WheelSpec { attachment: Vec3::new(0.88, -0.05, -1.32), radius: 0.35, rest_length: 0.42, steerable: false, driven: true },
            ],
            suspension_stiffness: 34.0,
            suspension_damping: 5.5,
            suspension_travel: 0.22,
            max_steer_deg: 28.0,
            max_engine_force: 680.0,
            max_brake_force: 1800.0,
        };
        world.add_vehicle(&spec).unwrap();
        let dt = WorldConfig::default().fixed_dt;
        for _ in 0..20 {
            world.advance(dt).unwrap();
        }
        (world, chassis.id)
    }

    #[test]
    fn five_gear_curve_reaches_high_cruise_speed_and_boost_exceeds_it() {
        let dt = WorldConfig::default().fixed_dt;
        let (mut world, car) = test_gt_world_with_car();
        world
            .vehicle_drive(&car, VehicleInput { throttle: 1.0, ..Default::default() })
            .unwrap();
        for _ in 0..420 {
            world.advance(dt).unwrap();
        }
        let cruise_speed = world.vehicle_state(&car).unwrap().speed;
        assert!(cruise_speed > 36.0, "expected cruise > 36 m/s (130 km/h), got {cruise_speed}");
        let (gear, _, _) = arcade_gear_curve(cruise_speed);
        assert!(gear >= 4, "expected G4 or G5 at cruise speed {cruise_speed}, got G{gear}");

        world
            .vehicle_drive(&car, VehicleInput { throttle: 1.0, boost: 1.0, ..Default::default() })
            .unwrap();
        for _ in 0..120 {
            world.advance(dt).unwrap();
        }
        let nitro_speed = world.vehicle_state(&car).unwrap().speed;
        assert!(nitro_speed > 45.0 && nitro_speed > cruise_speed + 4.0, "cruise={cruise_speed}, nitro={nitro_speed}");
    }

    #[test]
    fn gt_arcade_carving_turns_tight_radius_at_high_speed_without_spinning() {
        let dt = WorldConfig::default().fixed_dt;
        let (mut world, car) = test_gt_world_with_car();
        world
            .vehicle_drive(&car, VehicleInput { throttle: 1.0, ..Default::default() })
            .unwrap();
        for _ in 0..240 {
            world.advance(dt).unwrap();
        }
        let pre_speed = world.vehicle_state(&car).unwrap().speed;
        assert!(pre_speed > 30.0, "expected > 30 m/s before corner, got {pre_speed}");

        world
            .vehicle_drive(&car, VehicleInput { throttle: 1.0, steer: 0.6, ..Default::default() })
            .unwrap();
        for _ in 0..60 {
            world.advance(dt).unwrap();
        }
        let turned = world.vehicle_state(&car).unwrap();
        let up = world.state(&car).unwrap().transform.rotation * Vec3::Y;
        assert!(turned.yaw.abs() > 0.7, "expected crisp turn > 0.7 rad, got {}", turned.yaw);
        assert!(up.y > 0.90, "car rolled excessively during high-speed carve: up.y={}", up.y);
        assert!(turned.grounded_wheels >= 3, "{turned:?}");
        assert!(turned.drift_ratio < 0.35, "expected clean carving grip without spinout: drift={}", turned.drift_ratio);
    }

    #[test]
    fn straight_line_yaw_damping_stabilizes_exit() {
        let dt = WorldConfig::default().fixed_dt;
        let (mut world, car) = test_world_with_car();
        world
            .vehicle_drive(&car, VehicleInput { throttle: 1.0, steer: 0.65, ..Default::default() })
            .unwrap();
        for _ in 0..60 {
            world.advance(dt).unwrap();
        }
        let handle = world.handle(&car).unwrap();
        let initial_yaw_rate = world.world.bodies[handle].angvel().y.abs();
        assert!(initial_yaw_rate > 0.1, "expected nonzero turning yaw rate, got {initial_yaw_rate}");

        world
            .vehicle_drive(&car, VehicleInput { throttle: 1.0, steer: 0.0, ..Default::default() })
            .unwrap();
        for _ in 0..25 {
            world.advance(dt).unwrap();
        }
        let settled_yaw_rate = world.world.bodies[handle].angvel().y.abs();
        assert!(
            settled_yaw_rate < initial_yaw_rate * 0.35,
            "expected yaw rate to decay rapidly: initial={initial_yaw_rate}, settled={settled_yaw_rate}"
        );
    }

    #[test]
    fn arcade_gt_full_lock_at_high_speed_keeps_upright_and_bounded_yaw() {
        let dt = WorldConfig::default().fixed_dt;
        let (mut world, car) = test_gt_world_with_car();
        let handling = VehicleHandling::arcade_gt();
        world.set_vehicle_handling(&car, handling).unwrap();
        assert_eq!(world.vehicle_handling(&car), Some(handling));

        world
            .vehicle_drive(&car, VehicleInput { throttle: 1.0, ..Default::default() })
            .unwrap();
        for _ in 0..320 {
            world.advance(dt).unwrap();
        }
        let pre_speed = world.vehicle_state(&car).unwrap().speed;
        assert!(pre_speed >= 35.0, "expected >=35 m/s before full-lock test, got {pre_speed}");

        world
            .vehicle_drive(&car, VehicleInput { throttle: 1.0, steer: 1.0, ..Default::default() })
            .unwrap();
        let handle = world.handle(&car).unwrap();
        for _ in 0..180 {
            world.advance(dt).unwrap();
            let up = world.state(&car).unwrap().transform.rotation * Vec3::Y;
            assert!(up.y > 0.90, "arcade_gt rolled on full lock: up.y={}", up.y);
            let tel = world.vehicle_state(&car).unwrap();
            let yaw_rate = world.world.bodies[handle].angvel().y.abs();
            let limit = 1.15 * handling.lat_accel / tel.speed.abs().max(15.0);
            assert!(
                yaw_rate <= limit.max(handling.min_yaw_rate * 1.15) + 0.08,
                "yaw_rate={yaw_rate} exceeded limit={limit} at speed={}",
                tel.speed
            );
        }
        let post_speed = world.vehicle_state(&car).unwrap().speed;
        assert!(post_speed > 15.0, "expected speed > 15 m/s after 3s carve, got {post_speed}");
    }

    #[test]
    fn arcade_gt_mid_steer_is_proportional_not_saturated() {
        let dt = WorldConfig::default().fixed_dt;
        let measure_yaw = |steer: f32| -> f32 {
            let (mut world, car) = test_gt_world_with_car();
            world.set_vehicle_handling(&car, VehicleHandling::arcade_gt()).unwrap();
            world
                .vehicle_drive(&car, VehicleInput { throttle: 1.0, ..Default::default() })
                .unwrap();
            for _ in 0..300 {
                world.advance(dt).unwrap();
            }
            world
                .vehicle_drive(&car, VehicleInput { throttle: 1.0, steer, ..Default::default() })
                .unwrap();
            for _ in 0..45 {
                world.advance(dt).unwrap();
            }
            let handle = world.handle(&car).unwrap();
            world.world.bodies[handle].angvel().y.abs()
        };
        let yaw_quarter = measure_yaw(0.25);
        let yaw_half = measure_yaw(0.50);
        let ratio = yaw_half / yaw_quarter.max(1e-4);
        assert!(
            (1.6..=2.4).contains(&ratio),
            "expected proportional steer ratio in [1.6, 2.4], got {ratio} (0.25->{yaw_quarter}, 0.50->{yaw_half})"
        );
    }

    #[test]
    fn arcade_gt_low_speed_hairpin_keeps_crisp_turn_rate() {
        let dt = WorldConfig::default().fixed_dt;
        let (mut world, car) = test_gt_world_with_car();
        world.set_vehicle_handling(&car, VehicleHandling::arcade_gt()).unwrap();
        world
            .vehicle_drive(&car, VehicleInput { throttle: 1.0, ..Default::default() })
            .unwrap();
        for _ in 0..60 {
            world.advance(dt).unwrap();
        }
        let speed = world.vehicle_state(&car).unwrap().speed;
        assert!((8.0..=20.0).contains(&speed), "speed={speed}");
        world
            .vehicle_drive(&car, VehicleInput { throttle: 1.0, steer: 1.0, ..Default::default() })
            .unwrap();
        for _ in 0..45 {
            world.advance(dt).unwrap();
        }
        let handle = world.handle(&car).unwrap();
        let yaw_rate = world.world.bodies[handle].angvel().y.abs();
        assert!(yaw_rate >= 0.9, "expected low-speed hairpin yaw_rate >= 0.9, got {yaw_rate}");
    }

    #[test]
    fn set_vehicle_handling_rejects_invalid_configs() {
        let (mut world, car) = test_gt_world_with_car();
        let mut bad_nan = VehicleHandling::arcade_gt();
        bad_nan.cruise_speed = f32::NAN;
        assert!(world.set_vehicle_handling(&car, bad_nan).is_err());

        let mut bad_order = VehicleHandling::arcade_gt();
        bad_order.top_speed = bad_order.cruise_speed - 1.0;
        assert!(world.set_vehicle_handling(&car, bad_order).is_err());

        let mut bad_neg = VehicleHandling::arcade_gt();
        bad_neg.steer_gain = 0.0;
        assert!(world.set_vehicle_handling(&car, bad_neg).is_err());

        let mut bad_boost = VehicleHandling::arcade_gt();
        bad_boost.boost_speed = bad_boost.top_speed - 0.5;
        assert!(world.set_vehicle_handling(&car, bad_boost).is_err());
    }

    #[test]
    fn scaled_gear_curve_matches_baseline_at_46_and_scales_proportionally() {
        for step in 0..=110 {
            let speed = step as f32 * 0.5;
            assert_eq!(
                arcade_gear_curve_scaled(speed, 46.0),
                arcade_gear_curve(speed),
                "mismatch at speed={speed}"
            );
            let top = 50.0;
            let scaled_speed = speed * (top / 46.0);
            let (g0, r0, m0) = arcade_gear_curve(speed);
            let (g1, r1, m1) = arcade_gear_curve_scaled(scaled_speed, top);
            assert_eq!(g0, g1, "gear changed at speed={speed}");
            assert!((r0 - r1).abs() < 1e-5, "rpm mismatch {r0} vs {r1} at speed={speed}");
            assert!((m0 - m1).abs() < 1e-5, "torque mismatch {m0} vs {m1} at speed={speed}");
        }
        // Non-representable speeds must remain bit-exact at default 46.0 top speed
        for step in 0..=120 {
            let speed = step as f32 * 0.37 + 0.013;
            let v = speed.abs();
            let (gear_ref, rpm_ref, base_ref) = if v < 10.56 {
                (1, 0.12 + 0.88 * (v / 10.56), 1.40)
            } else if v < 20.0 {
                (2, 0.26 + 0.74 * ((v - 10.56) / (20.0 - 10.56)), 1.22)
            } else if v < 29.44 {
                (3, 0.28 + 0.72 * ((v - 20.0) / (29.44 - 20.0)), 1.08)
            } else if v < 38.33 {
                (4, 0.30 + 0.70 * ((v - 29.44) / (38.33 - 29.44)), 0.96)
            } else {
                (5, (0.32 + 0.68 * ((v - 38.33) / 14.0)).clamp(0.32, 1.0), 0.86)
            };
            let rpm_clamped = rpm_ref.clamp(0.0, 1.0);
            let shape = if rpm_clamped > 0.94 {
                0.88
            } else {
                0.94 + 0.11 * (1.0 - ((rpm_clamped - 0.55) / 0.45).abs()).max(0.0)
            };
            let expected = (gear_ref, rpm_clamped, base_ref * shape);
            let actual = arcade_gear_curve_scaled(speed, 46.0);
            assert_eq!(actual.0, expected.0, "bit-exact gear mismatch at {speed}");
            assert_eq!(actual.1.to_bits(), expected.1.to_bits(), "bit-exact rpm mismatch at {speed}");
            assert_eq!(actual.2.to_bits(), expected.2.to_bits(), "bit-exact torque mismatch at {speed}");
        }
    }
}
