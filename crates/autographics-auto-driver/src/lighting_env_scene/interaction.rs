//! Common pointer picking and camera state for the lighting-env surface.

use ace_av::age_package::ObservedCameraController3d;
use ace_core::atom_text::Span;
use ace_core::source::age_component::ScenarioOp;
use ace_core::source::ast::{Expr, ExprKind, Ident, NamedCtorField, TypeWord};
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::{
    CameraControlConfig, CameraControlInput, CameraController3d, CameraMode,
};
use agp::render3d::raycast::{PickMesh, RaycastQuery, ScreenRay, Viewport3d};
use agp::render3d::Camera3d;
use glam::{Vec2, Vec3};
use std::collections::{btree_map::Entry, BTreeMap};

use super::{LightingEnvSession, ProjectedLightingEnv};

#[derive(Clone, Debug, serde::Serialize, PartialEq)]
pub struct PickingEvent3d {
    pub hit: bool,
    pub node_id: String,
    pub instance_id: Option<u32>,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub distance: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum PointerPhase3d {
    Move,
    Down,
    Up,
}

impl PointerPhase3d {
    fn message(self) -> &'static str {
        match self {
            Self::Move => "RaycastMove",
            Self::Down => "RaycastDown",
            Self::Up => "RaycastUp",
        }
    }
}

impl ProjectedLightingEnv {
    pub(super) fn advance_camera(
        &mut self,
        previous: &Self,
        input: CameraControlInput,
        dt: f32,
    ) -> Result<(), String> {
        let Some(controller) = &mut self.controller else {
            if input != CameraControlInput::default() {
                return Err("cameraController3d: input requires a controller".into());
            }
            return Ok(());
        };
        let config = controller.config();
        if let Some(old) = &previous.controller {
            let mut old_config = old.config();
            if matches!(config.mode, CameraMode::Orbit | CameraMode::Follow) {
                old_config.target = config.target;
            }
            if old_config == config {
                *controller = old.clone();
            }
        }
        self.camera = controller
            .step(input, self.camera_target, dt, self.camera.projection)
            .map_err(|error| error.to_string())?;
        self.view_proj = self.camera.view_proj();
        self.frame.eye_pos = self.camera.eye;
        self.frame.camera_vp = Some(self.view_proj);
        Ok(())
    }
}

impl LightingEnvSession {
    pub fn camera(&self) -> &Camera3d {
        &self.current.camera
    }

    pub fn camera_controls(&self) -> Option<CameraControlConfig> {
        self.current
            .controller
            .as_ref()
            .map(CameraController3d::config)
    }

    pub fn raycast3d(&self, logical: Vec2, scale_factor: f32) -> Result<PickingEvent3d, String> {
        if self.session.is_stopped() {
            return Err("raycast3d: scene is closed".into());
        }
        let ray = ScreenRay::from_logical_pointer(
            &self.current.camera,
            Viewport3d {
                physical_size: self.pixels.map(|value| value as u32),
                scale_factor,
            },
            logical,
        )
        .map_err(|error| error.to_string())?;
        let mut query = ray.map(RaycastQuery::new);
        if let Some(query) = &mut query {
            let mut geometries = BTreeMap::new();
            for entry in &self.current.picks {
                let batch = &self.current.frame.batches[entry.batch];
                let geometry = match geometries.entry(&batch.mesh) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => {
                        let (model, index, _) = &self.current.models[&batch.mesh];
                        entry.insert(
                            PickMesh::new(&model.meshes[*index])
                                .map_err(|error| error.to_string())?,
                        )
                    }
                };
                for (index, item) in batch.items.iter().enumerate() {
                    query
                        .test_mesh(
                            &entry.name,
                            entry.instanced.then_some(index as u32),
                            geometry,
                            item.model,
                        )
                        .map_err(|error| error.to_string())?;
                }
            }
        }
        Ok(match query.and_then(RaycastQuery::finish) {
            Some(hit) => PickingEvent3d {
                hit: true,
                node_id: hit.node_id.to_owned(),
                instance_id: hit.instance_id,
                point: hit.point.to_array(),
                normal: hit.normal.to_array(),
                distance: hit.distance,
            },
            None => PickingEvent3d {
                hit: false,
                node_id: String::new(),
                instance_id: None,
                point: [0.0; 3],
                normal: [0.0; 3],
                distance: 0.0,
            },
        })
    }

    pub fn pointer_event(
        &mut self,
        runtime: &mut SurfaceRuntime,
        phase: PointerPhase3d,
        logical: Vec2,
        scale_factor: f32,
    ) -> Result<PickingEvent3d, String> {
        let hit = self.raycast3d(logical, scale_factor)?;
        let Some(component) = self.session.compiled().description.components.first() else {
            return Ok(hit);
        };
        if !component
            .handler_msgs
            .iter()
            .any(|msg| msg == phase.message())
        {
            return Ok(hit);
        }
        let span = Span { start: 0, end: 0 };
        let expr = |kind| Expr { kind, span };
        let ident = |name: &str| Ident {
            name: name.into(),
            span,
        };
        let scalar = |value: f32| {
            expr(ExprKind::TypedLit {
                ty: TypeWord::Float,
                bits: u64::from(value.to_bits()),
            })
        };
        let vector = |values: [f32; 3]| {
            expr(ExprKind::CtorNamed {
                ty: ident("Vec3"),
                args: Vec::new(),
                fields: ["x", "y", "z"]
                    .into_iter()
                    .zip(values)
                    .map(|(name, value)| NamedCtorField {
                        name: ident(name),
                        value: scalar(value),
                        span,
                    })
                    .collect(),
            })
        };
        let args = vec![
            expr(ExprKind::BoolLit(hit.hit)),
            expr(ExprKind::StrLit(hit.node_id.clone())),
            expr(ExprKind::IntLit(hit.instance_id.map_or(-1, |id| id as i32))),
            vector(hit.point),
            vector(hit.normal),
            scalar(hit.distance),
        ];
        self.dispatch_av(
            runtime,
            vec![ScenarioOp::ForNode {
                node: 0,
                op: Box::new(ScenarioOp::SendArgs {
                    instance: 0,
                    msg: phase.message().into(),
                    args,
                }),
            }],
            0.0,
        )?;
        Ok(hit)
    }
}

pub(super) fn camera_config(
    control: &ObservedCameraController3d,
) -> Result<CameraControlConfig, String> {
    let mode = match control.mode.as_str() {
        "orbit" => CameraMode::Orbit,
        "follow" => CameraMode::Follow,
        "first_person" => CameraMode::FirstPerson,
        "fly" => CameraMode::Fly,
        other => return Err(format!("cameraController3d: invalid mode {other:?}")),
    };
    Ok(CameraControlConfig {
        mode,
        target: Vec3::from_array(control.target),
        distance: control.distance,
        min_distance: control.min_distance,
        max_distance: control.max_distance,
        yaw: control.yaw,
        pitch: control.pitch,
        min_pitch: control.min_pitch,
        max_pitch: control.max_pitch,
        damping: control.damping,
        move_speed: control.move_speed,
        look_sensitivity: control.look_sensitivity,
        auto_rotate: control.auto_rotate,
        pointer_lock: control.pointer_lock,
    })
}
