use glam::Vec3;
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
use rapier3d::prelude::{Capsule, PhysicsWorld, QueryFilter, RigidBodyHandle};

use super::math_bridge::{from_physics_vector, to_physics_vector};
use super::world::positive;
use super::{BodyId, PhysicsError, PhysicsWorldState};

#[derive(Debug, Clone)]
pub struct CharacterSpec {
    pub body: BodyId,
    pub radius: f32,
    pub half_height: f32,
    pub max_slope_deg: f32,
    pub step_height: f32,
    pub snap_to_ground: f32,
    pub jump_speed: f32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct CharacterState {
    pub grounded: bool,
    pub sliding: bool,
}

#[derive(Clone)]
pub(super) struct Character {
    body: RigidBodyHandle,
    shape: Capsule,
    controller: KinematicCharacterController,
    jump_speed: f32,
    requested_velocity: Vec3,
    jump_pending: bool,
    vertical_speed: f32,
    launched_horizontal: Vec3,
    state: CharacterState,
}

impl PhysicsWorldState {
    pub fn add_character(&mut self, spec: &CharacterSpec) -> Result<(), PhysicsError> {
        let handle = self.handle(&spec.body)?;
        if !self.world.bodies[handle].is_kinematic() || self.characters.contains_key(&spec.body) {
            return Err(PhysicsError(
                "physics.character: expected an unbound kinematic body".into(),
            ));
        }
        if !positive(spec.radius)
            || !positive(spec.half_height)
            || !positive(spec.jump_speed)
            || !(0.0..90.0).contains(&spec.max_slope_deg)
            || !(0.0..=10.0).contains(&spec.step_height)
            || !(0.0..=10.0).contains(&spec.snap_to_ground)
        {
            return Err(PhysicsError(
                "physics.character: invalid dimensions or limits".into(),
            ));
        }
        let slope = spec.max_slope_deg.to_radians();
        self.characters.insert(
            spec.body.clone(),
            Character {
                body: handle,
                shape: Capsule::new_y(spec.half_height, spec.radius),
                controller: KinematicCharacterController {
                    autostep: (spec.step_height > 0.0).then_some(CharacterAutostep {
                        max_height: CharacterLength::Absolute(spec.step_height),
                        min_width: CharacterLength::Absolute(spec.radius),
                        include_dynamic_bodies: false,
                    }),
                    max_slope_climb_angle: slope,
                    min_slope_slide_angle: slope,
                    snap_to_ground: (spec.snap_to_ground > 0.0)
                        .then_some(CharacterLength::Absolute(spec.snap_to_ground)),
                    ..KinematicCharacterController::default()
                },
                jump_speed: spec.jump_speed,
                requested_velocity: Vec3::ZERO,
                jump_pending: false,
                vertical_speed: 0.0,
                launched_horizontal: Vec3::ZERO,
                state: CharacterState::default(),
            },
        );
        Ok(())
    }

    pub fn character_move(
        &mut self,
        id: &BodyId,
        desired_velocity: Vec3,
        jump: bool,
    ) -> Result<(), PhysicsError> {
        if !desired_velocity.length_squared().is_finite() || desired_velocity.y != 0.0 {
            return Err(PhysicsError(
                "physics.character: expected a finite horizontal velocity".into(),
            ));
        }
        let character = self.characters.get_mut(id).ok_or_else(|| {
            PhysicsError(format!("physics.character: unknown controller for {id:?}"))
        })?;
        character.requested_velocity = desired_velocity;
        character.jump_pending |= jump;
        Ok(())
    }

    pub fn character_state(&self, id: &BodyId) -> Option<CharacterState> {
        Some(self.characters.get(id)?.state)
    }

    pub fn add_trigger_velocity(&mut self, id: &BodyId, delta: Vec3) -> Result<(), PhysicsError> {
        if let Some(character) = self.characters.get_mut(id) {
            let speed = character.vertical_speed + delta.y;
            let launched = character.launched_horizontal + delta.with_y(0.0);
            if !speed.is_finite() || !launched.is_finite() {
                return Err(PhysicsError("physics.trigger: non-finite launch velocity".into()));
            }
            character.vertical_speed = speed;
            character.launched_horizontal = launched;
            character.state.grounded = false;
            return Ok(());
        }
        let handle = self.handle(id)?;
        if self.world.bodies[handle].is_dynamic() {
            let velocity = from_physics_vector(self.world.bodies[handle].linvel());
            self.set_linear_velocity(id, velocity + delta)?;
        }
        Ok(())
    }
}

impl Character {
    pub(super) fn step(
        &mut self,
        world: &mut PhysicsWorld,
        query_preview: Option<&PhysicsWorld>,
        dt: f32,
    ) {
        let jumping = std::mem::take(&mut self.jump_pending) && self.state.grounded;
        self.vertical_speed = if jumping {
            self.jump_speed
        } else {
            self.vertical_speed + world.gravity.y * dt
        };
        let desired = self.requested_velocity + self.launched_horizontal + Vec3::Y * self.vertical_speed;
        let mut pose = *world.bodies[self.body].position();
        let source = query_preview.unwrap_or(world);
        let queries = source.query_pipeline_with_filter(
            QueryFilter::default()
                .exclude_sensors()
                .exclude_rigid_body(self.body),
        );
        let movement = self.controller.move_shape(
            dt,
            &queries,
            &self.shape,
            &pose,
            to_physics_vector(desired * dt),
            |_| {},
        );
        self.state = CharacterState {
            grounded: movement.grounded && !jumping,
            sliding: movement.is_sliding_down_slope,
        };
        if self.state.grounded {
            self.launched_horizontal = Vec3::ZERO;
        } else {
            self.launched_horizontal *= (-1.8 * dt).exp();
        }
        if self.state.grounded || (self.vertical_speed > 0.0 && movement.translation.y <= 0.0) {
            self.vertical_speed = 0.0;
        }
        pose.translation += movement.translation;
        world.bodies[self.body].set_next_kinematic_position(pose);
    }
}
