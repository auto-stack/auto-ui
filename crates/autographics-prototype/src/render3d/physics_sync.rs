use std::collections::BTreeSet;

use glam::Mat4;

use crate::physics3d::{BodyId, PhysicsWorldState};

use super::lighting_env::{LightingEnvError, LightingEnvFrame};

/// Maps a body to one existing mesh occurrence in a lighting frame.
#[derive(Clone, Debug)]
pub struct PhysicsRenderBinding {
    pub body: BodyId,
    pub batch: usize,
    pub item: usize,
    /// Local mesh transform relative to the rigid body. Identity for a primitive.
    pub body_from_mesh: Mat4,
}

impl LightingEnvFrame {
    pub fn apply_body_transforms(
        &mut self,
        world: &PhysicsWorldState,
        bindings: &[PhysicsRenderBinding],
    ) -> Result<(), LightingEnvError> {
        if bindings.len() > self.total_instances {
            return Err(LightingEnvError::Invalid(
                "physics bindings exceed rendered instances",
            ));
        }
        let mut destinations = BTreeSet::new();
        let mut updates = Vec::with_capacity(bindings.len());
        for binding in bindings {
            let destination = (binding.batch, binding.item);
            let exists = self
                .batches
                .get(binding.batch)
                .is_some_and(|batch| binding.item < batch.items.len());
            if !exists || !destinations.insert(destination) {
                return Err(LightingEnvError::Invalid(
                    "physics render destination is missing or repeated",
                ));
            }
            let state = world
                .state(&binding.body)
                .ok_or(LightingEnvError::Invalid("physics render body is missing"))?;
            let model = state.transform.to_matrix() * binding.body_from_mesh;
            if !model.is_finite() {
                return Err(LightingEnvError::Invalid(
                    "physics render transform must be finite",
                ));
            }
            updates.push((destination, model));
        }
        for ((batch, item), model) in updates {
            self.batches[batch].items[item].model = model;
        }
        Ok(())
    }
}
