//! Checked AV app state and scene projection for the camera acceptance sample.
use ace_av::age_package::{observe_lighting_env, ExecLimits};
use agp::assets::ModelData;
use agp::render3d::procedural::generate_primitive;
use agp::render3d::{Camera3d, Projection};
use glam::{Mat4, Vec3};

use crate::age_session::AgeSession;
use crate::procedural_scene::spec_from_observed;

pub const WINDOW_SIZE: [f32; 2] = [400.0, 320.0];
pub const SCENE_SIZE: [f32; 2] = [320.0, 220.0];
pub const SCENE_OFFSET: [f32; 2] = [16.0, 76.0];

pub struct CameraSample {
    session: AgeSession,
    label: String,
    message: String,
}

pub struct SceneProjection {
    pub model: ModelData,
    pub transform: Mat4,
    pub color: [f32; 4],
    pub camera: Camera3d,
}

impl CameraSample {
    pub fn open(source: String) -> Result<Self, String> {
        let session = AgeSession::open_lighting_env_modules(&[("main".into(), source)], "main")
            .map_err(|errors| errors.join("; "))?;
        let observed = session.observe_component(0)?;
        let label = observed
            .instance_texts
            .first()
            .and_then(|texts| texts.first())
            .filter(|label| !label.is_empty())
            .ok_or("camera sample has no button label")?
            .clone();
        let messages = session.view_events_of(0)?;
        let [(_, message, _)] = messages.as_slice() else {
            return Err("camera sample requires one authored button binding".into());
        };
        Ok(Self {
            session,
            label,
            message: message.clone(),
        })
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn click(&mut self) -> Result<(), String> {
        self.session
            .send(&self.message)
            .map_err(|errors| errors.join("; "))?;
        Ok(())
    }

    pub fn pose(&self) -> Result<i32, String> {
        self.session
            .observe_component(0)?
            .instance_states
            .first()
            .and_then(|fields| fields.first())
            .copied()
            .ok_or_else(|| "camera sample has no pose state".into())
    }

    pub fn projection(&self) -> Result<SceneProjection, String> {
        let observed =
            observe_lighting_env(self.session.compiled(), 0, 0, None, &ExecLimits::default())?
                .ok_or("camera sample has no scene")?;
        let camera = observed
            .camera
            .ok_or("camera sample has no authored camera")?;
        let scene = observed.procedural.ok_or("camera sample has no geometry")?;
        let [primitive] = scene.primitives.as_slice() else {
            return Err("camera sample requires one static mesh".into());
        };
        let model = generate_primitive(&spec_from_observed(&primitive.spec)?)
            .map_err(|error| error.to_string())?;
        Ok(SceneProjection {
            model,
            transform: Mat4::from_translation(Vec3::from_array(primitive.position)),
            color: [
                primitive.color[0],
                primitive.color[1],
                primitive.color[2],
                1.0,
            ],
            camera: Camera3d {
                eye: Vec3::from_array(camera.eye),
                target: Vec3::from_array(camera.target),
                up: Vec3::Y,
                projection: Projection::Perspective {
                    fov_y_deg: camera.fov,
                    aspect: SCENE_SIZE[0] / SCENE_SIZE[1],
                    near: 0.1,
                    far: 100.0,
                },
            },
        })
    }
}
