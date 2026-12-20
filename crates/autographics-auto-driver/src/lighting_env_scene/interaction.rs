//! Common pointer picking and camera state for the lighting-env surface.

use ace_av::age_package::{InteractionEventSession, ObservedCameraController3d};
use ace_core::source::age_package::{AgePackageCompilation, AgeSceneElement, AgeViewExit};
use ace_core::source::age_resources::MODEL3D_GLB_SYMBOL;
use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::{
    CameraControlConfig, CameraControlInput, CameraController3d, CameraMode,
};
use agp::render3d::raycast::{PickMesh, RaycastQuery, ScreenRay, Viewport3d};
use agp::render3d::Camera3d;
use glam::{Mat4, Vec2, Vec3};
use std::collections::{btree_map::Entry, BTreeMap};

use super::{LightingEnvSession, ProjectedLightingEnv};

pub(super) struct InteractionProfile {
    pub component: usize,
    pub events: Option<InteractionEventSession>,
}

impl InteractionProfile {
    pub(super) fn component(compiled: &AgePackageCompilation) -> Result<usize, String> {
        let entry = &compiled.description.entry;
        let mut roots = compiled
            .description
            .components
            .iter()
            .enumerate()
            .filter(|(_, node)| &node.module == entry && node.exits.contains(&AgeViewExit::View3d));
        let (component, _) = roots
            .next()
            .ok_or("interaction-camera: entry requires a view-3d node")?;
        if roots.next().is_some() {
            return Err("interaction-camera: entry must name a single view-3d node".into());
        }
        Ok(component)
    }

    pub(super) fn open(
        compiled: &AgePackageCompilation,
        modules: &[(String, String)],
        capabilities: &[&str],
    ) -> Result<Self, String> {
        let component = Self::component(compiled)?;
        let entry = &compiled.description.entry;
        let root = &compiled.description.components[component];
        let file_backed_scene = root
            .scene
            .iter()
            .any(|row| {
                matches!(
                    row.element,
                    AgeSceneElement::Physics3d(_)
                        | AgeSceneElement::ParticleEmitter3d(_)
                        | AgeSceneElement::DeformModel3d(_)
                )
            })
            && compiled
                .description
                .resources
                .iter()
                .any(|resource| resource.op == MODEL3D_GLB_SYMBOL);
        let events = if root.handler_msgs.is_empty() && !file_backed_scene {
            None
        } else {
            let inputs: Vec<_> = modules
                .iter()
                .map(|(id, source)| PackageModuleInput {
                    package: "app".into(),
                    version: "1.0.0".into(),
                    id: id.clone(),
                    source: source.clone(),
                    provider: None,
                })
                .collect();
            let caps: Vec<_> = std::iter::once(PACKAGES_CAPABILITY)
                .chain(capabilities.iter().copied())
                .map(str::to_owned)
                .collect();
            Some(InteractionEventSession::open(
                &inputs, entry, &root.name, &caps,
            )?)
        };
        Ok(Self { component, events })
    }
}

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
    pub(super) fn camera_to_world(&self) -> Mat4 {
        let forward = (self.camera.target - self.camera.eye).normalize();
        let right = forward.cross(self.camera.up).normalize();
        let up = right.cross(forward);
        Mat4::from_cols(
            right.extend(0.0),
            up.extend(0.0),
            (-forward).extend(0.0),
            self.camera.eye.extend(1.0),
        )
    }

    pub(super) fn place_view_space(&mut self) {
        if self.view_space.is_empty() {
            return;
        }
        let camera_to_world = self.camera_to_world();
        for &(index, local, _) in &self.view_space {
            self.frame.batches[index].items[0].model = camera_to_world * local;
        }
    }

    pub(super) fn advance_camera(
        &mut self,
        previous: &Self,
        input: CameraControlInput,
        dt: f32,
    ) -> Result<(), String> {
        self.advance_camera_with_overrides(previous, input, dt, 0.0, None)
    }

    pub(super) fn advance_camera_with_overrides(
        &mut self,
        previous: &Self,
        mut input: CameraControlInput,
        dt: f32,
        eye_y_offset: f32,
        fov_override: Option<f32>,
    ) -> Result<(), String> {
        let Some(controller) = &mut self.controller else {
            if input != CameraControlInput::default() {
                return Err("cameraController3d: input requires a controller".into());
            }
            return Ok(());
        };
        let config = controller.config();
        let first_person_body =
            config.mode == CameraMode::FirstPerson && self.physics_camera_attached;
        if let Some(old) = &previous.controller {
            let mut old_config = old.config();
            if first_person_body || matches!(config.mode, CameraMode::Orbit | CameraMode::Follow) {
                old_config.target = config.target;
            }
            if old_config == config {
                *controller = old.clone();
            }
        }
        if first_person_body {
            // Rapier owns translation, while the controller retains mouse look.
            self.camera_target.y += eye_y_offset;
            controller.attach_eye(self.camera_target);
            input.movement = Vec3::ZERO;
        }
        if let Some((yaw, bank)) = self.physics_camera_heading {
            controller.track_heading(yaw, bank);
        }
        let mut projection = self.camera.projection;
        if let (Some(fov_deg), agp::render3d::Projection::Perspective { fov_y_deg, .. }) =
            (fov_override, &mut projection)
        {
            *fov_y_deg = fov_deg;
        }
        self.camera = controller
            .step(input, self.camera_target, dt, projection)
            .map_err(|error| error.to_string())?;
        self.view_proj = self.camera.view_proj();
        self.frame.eye_pos = self.camera.eye;
        self.frame.camera_vp = Some(self.view_proj);
        self.place_view_space();
        Ok(())
    }

    pub(super) fn apply_ots_spring_arm(
        &mut self,
        ots_offset: Vec3,
        distance_override: Option<f32>,
        floor_y: Option<f32>,
        terrain_clearance: f32,
    ) {
        let fwd = (self.camera.target - self.camera.eye).normalize_or_zero();
        if fwd.length_squared() < 0.01 {
            return;
        }
        let right = fwd.cross(self.camera.up).normalize_or_zero();
        let cam_up = right.cross(fwd);
        if let Some(dist) = distance_override {
            self.camera.eye = self.camera.target - fwd * dist;
        }
        if ots_offset != Vec3::ZERO {
            let shift = right * ots_offset.x + cam_up * ots_offset.y;
            self.camera.eye += shift;
            self.camera.target += shift;
        }
        if terrain_clearance > 0.0 {
            if let Some(fy) = floor_y {
                let min_eye_y = fy + terrain_clearance;
                if self.camera.eye.y < min_eye_y {
                    self.camera.eye.y = min_eye_y;
                }
            }
        }
        self.view_proj = self.camera.view_proj();
        self.frame.eye_pos = self.camera.eye;
        self.frame.camera_vp = Some(self.view_proj);
        self.place_view_space();
    }

    pub(super) fn apply_fps_tactical_camera(
        &mut self,
        lateral_offset: f32,
        roll_rad: f32,
        third_person_dist: Option<f32>,
        third_person_offset: Vec3,
        hide_view_space: bool,
        wall_raycast: impl Fn(Vec3, Vec3, f32) -> Option<f32>,
    ) {
        if lateral_offset.abs() <= 1e-4
            && roll_rad.abs() <= 1e-4
            && third_person_dist.is_none()
            && !hide_view_space
        {
            return;
        }
        let fwd = (self.camera.target - self.camera.eye).normalize_or_zero();
        if fwd.length_squared() < 0.01 {
            return;
        }
        let right = fwd.cross(Vec3::Y).normalize_or_zero();
        let cam_up = right.cross(fwd);

        if lateral_offset.abs() > 1e-4 {
            let dir = right * lateral_offset.signum();
            let req = lateral_offset.abs();
            let clamped = match wall_raycast(self.camera.eye, dir, req + 0.22) {
                Some(hit_dist) => (hit_dist - 0.22).clamp(0.0, req),
                None => req,
            };
            let shift = dir * clamped;
            self.camera.eye += shift;
            self.camera.target += shift;
        }

        if roll_rad.abs() > 1e-4 {
            self.camera.up = glam::Quat::from_axis_angle(fwd, roll_rad) * Vec3::Y;
        }

        if let Some(req_dist) = third_person_dist {
            let head = self.camera.eye;
            let shift_vec =
                -fwd * req_dist + right * third_person_offset.x + cam_up * third_person_offset.y;
            let shift_len = shift_vec.length();
            if shift_len > 1e-4 {
                let shift_dir = shift_vec / shift_len;
                let clamped_len = match wall_raycast(head, shift_dir, shift_len + 0.25) {
                    Some(hit_dist) => (hit_dist - 0.25).clamp(0.55, shift_len),
                    None => shift_len,
                };
                self.camera.eye = head + shift_dir * clamped_len;
                self.camera.target = head + fwd * 18.0 + right * (third_person_offset.x * 0.25);
            }
        }

        self.view_proj = self.camera.view_proj();
        self.frame.eye_pos = self.camera.eye;
        self.frame.camera_vp = Some(self.view_proj);
        if hide_view_space {
            for &(index, _, _) in &self.view_space {
                if let Some(item) = self.frame.batches[index].items.first_mut() {
                    item.model = Mat4::ZERO;
                }
            }
        } else {
            self.place_view_space();
        }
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
        let ray = ScreenRay::from_render_projection(
            self.current.view_proj,
            Viewport3d::surface_size(self.pixels, scale_factor),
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
        let mut result = match query.and_then(RaycastQuery::finish) {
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
        };
        let ls_ref = self
            .large_scene
            .as_ref()
            .or_else(|| self.wave3.as_ref().map(|w| &w.large_scene));
        if let (Some(ray), Some(large_scene)) = (ray, ls_ref) {
            if let Some(ls_hit) = large_scene.raycast(ray)? {
                if !result.hit || ls_hit.distance < result.distance {
                    result = ls_hit;
                }
            }
        }
        Ok(result)
    }

    pub fn pointer_event(
        &mut self,
        runtime: &mut SurfaceRuntime,
        phase: PointerPhase3d,
        logical: Vec2,
        scale_factor: f32,
    ) -> Result<PickingEvent3d, String> {
        let hit = self.raycast3d(logical, scale_factor)?;
        let ls_mut = self
            .large_scene
            .as_mut()
            .or_else(|| self.wave3.as_mut().map(|w| &mut w.large_scene));
        if let Some(large_scene) = ls_mut {
            if let Some(ray) = ScreenRay::from_render_projection(
                self.current.view_proj,
                Viewport3d::surface_size(self.pixels, scale_factor),
                logical,
            )
            .map_err(|error| error.to_string())?
            {
                large_scene.apply_pick(ray, &hit, matches!(phase, PointerPhase3d::Down))?;
            }
        }
        let Some(profile) = &self.interaction else {
            return Ok(hit);
        };
        let component = &self.session.compiled().description.components[profile.component];
        if component
            .handler_msgs
            .iter()
            .any(|message| message == phase.message())
        {
            if self.wave2.is_some() {
                let args = ace_core::source::age_package::w2::raycast_args(
                    hit.hit,
                    &hit.node_id,
                    hit.instance_id.map_or(-1, |id| id as i32),
                    hit.point,
                    hit.normal,
                    hit.distance,
                );
                self.step_wave2(
                    runtime,
                    super::wave2::Wave2Input {
                        pointer: Some((phase.message(), &args)),
                        ..Default::default()
                    },
                )?;
                return Ok(hit);
            }
            self.dispatch_interaction(runtime, 0.0, |events, limits| {
                events.pick(
                    phase.message(),
                    hit.hit,
                    &hit.node_id,
                    hit.instance_id.map_or(-1, |id| id as i32),
                    hit.point,
                    hit.normal,
                    hit.distance,
                    limits,
                )
            })?;
        } else if self.wave3.is_some() && matches!(phase, PointerPhase3d::Down) && hit.hit {
            self.step_wave3(runtime, 0.0, CameraControlInput::default(), None, &[], None)?;
        } else if self.large_scene.is_some() && matches!(phase, PointerPhase3d::Down) && hit.hit {
            self.step_large_scene(runtime, 0.0, CameraControlInput::default(), None, None)?;
        }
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
