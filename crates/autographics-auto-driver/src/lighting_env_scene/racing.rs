//! Racing session helpers for `LightingEnvSession`: runtime handling overrides and telemetry queries.

use agp::physics3d::VehicleHandling;

use super::LightingEnvSession;

impl LightingEnvSession {
    /// Apply custom runtime handling parameters to the active vehicle and cache them across resets.
    pub fn set_vehicle_handling(&mut self, handling: VehicleHandling) -> Result<(), String> {
        handling.validate().map_err(|error| error.to_string())?;
        self.vehicle_handling = Some(handling);
        self.reapply_vehicle_handling()
    }

    /// Current cached handling override, if any.
    pub fn vehicle_handling(&self) -> Option<VehicleHandling> {
        self.vehicle_handling
    }

    /// Current chassis up-vector Y component (`1.0` = flat upright, `< 0.0` = inverted).
    pub fn vehicle_up_y(&self) -> Option<f32> {
        self.physics.as_ref()?.first_vehicle_up_y()
    }

    pub(super) fn reapply_vehicle_handling(&mut self) -> Result<(), String> {
        let Some(handling) = self.vehicle_handling else {
            return Ok(());
        };
        if let Some(physics) = self.physics.as_mut() {
            physics.set_first_vehicle_handling(handling)?;
        }
        Ok(())
    }
}
