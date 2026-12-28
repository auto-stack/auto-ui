//! Checked AV app state and scene projection for the camera acceptance sample.
use std::path::PathBuf;

use ace_av::age_package::{observe_lighting_env, ExecLimits};
use agp::assets::ModelData;
use agp::render3d::procedural::generate_primitive;
use agp::render3d::{Camera3d, Projection};
use glam::{Mat4, Vec3};

use crate::age_session::checked_events::{CheckedIdentity, M4CheckedEvents, CHECKER};
use crate::age_session::AgeSession;
use crate::procedural_scene::spec_from_observed;

pub const WINDOW_SIZE: [f32; 2] = [400.0, 320.0];
pub const SCENE_SIZE: [f32; 2] = [320.0, 220.0];
pub const SCENE_OFFSET: [f32; 2] = [16.0, 76.0];

/// Explicit AACE (`M4CE/1`) configuration for [`CameraSample::open_checked_aace`].
#[derive(Clone, Debug)]
pub struct CameraAaceConfig {
    pub tool: PathBuf,
    pub gen1: PathBuf,
    pub state_root: PathBuf,
    pub identity: CheckedIdentity,
    pub timeout_ms: u64,
}

impl CameraAaceConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !self.tool.is_absolute() || !self.tool.is_file() {
            return Err(format!(
                "aace.camera/invalid-tool: tool must be an existing absolute file: {}",
                self.tool.display()
            ));
        }
        if !self.gen1.is_absolute() {
            return Err(format!(
                "aace.camera/invalid-gen1: gen1 dir must be absolute: {}",
                self.gen1.display()
            ));
        }
        if !self.gen1.join("compile.manifest").is_file() {
            return Err(format!(
                "aace.camera/missing-manifest: {} has no compile.manifest",
                self.gen1.display()
            ));
        }
        if !self.state_root.is_absolute() {
            return Err(format!(
                "aace.camera/invalid-state-root: state root must be absolute: {}",
                self.state_root.display()
            ));
        }
        if !is_hex64(&self.identity.package) {
            return Err(
                "aace.camera/invalid-identity: package id must be 64 lowercase hex characters"
                    .into(),
            );
        }
        if !is_hex64(&self.identity.compiler) {
            return Err(
                "aace.camera/invalid-identity: compiler id must be 64 lowercase hex characters"
                    .into(),
            );
        }
        if !(1..=300_000).contains(&self.timeout_ms) {
            return Err(format!(
                "aace.camera/invalid-timeout: timeout_ms {} outside 1..=300000",
                self.timeout_ms
            ));
        }
        Ok(())
    }
}

fn is_hex64(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Verifiable backend witness emitted alongside camera application state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CameraWitness {
    pub event_backend: &'static str,
    pub m4ce_witness: bool,
    pub producer_identity: Option<CheckedIdentity>,
    pub checked_component: Option<String>,
    pub checked_body_generation: Option<u64>,
    pub dispatched_events: u64,
}

impl CameraWitness {
    pub fn to_json_fields(&self, map: &mut serde_json::Map<String, serde_json::Value>) {
        map.insert(
            "event_backend".into(),
            serde_json::Value::String(self.event_backend.to_owned()),
        );
        map.insert(
            "m4ce_witness".into(),
            serde_json::Value::Bool(self.m4ce_witness),
        );
        if let Some(id) = &self.producer_identity {
            map.insert(
                "producer_identity".into(),
                serde_json::json!({
                    "package": id.package,
                    "compiler": id.compiler,
                    "checker": CHECKER,
                }),
            );
        }
        if let Some(component) = &self.checked_component {
            map.insert(
                "checked_component".into(),
                serde_json::Value::String(component.clone()),
            );
        }
        if let Some(body_gen) = self.checked_body_generation {
            map.insert("checked_body_generation".into(), serde_json::json!(body_gen));
        }
        map.insert(
            "dispatched_events".into(),
            serde_json::json!(self.dispatched_events),
        );
    }
}

pub struct CameraSample {
    session: AgeSession,
    label: String,
    message: String,
    aace_identity: Option<CheckedIdentity>,
    checked_component: Option<String>,
    checked_body_generation: Option<u64>,
    dispatched_events: u64,
}

pub struct SceneProjection {
    pub model: ModelData,
    pub transform: Mat4,
    pub color: [f32; 4],
    pub camera: Camera3d,
}

impl CameraSample {
    /// Open the default RACE camera session (zero AACE probes).
    pub fn open(source: String) -> Result<Self, String> {
        let session = AgeSession::open_lighting_env_modules(&[("main".into(), source)], "main")
            .map_err(|errors| errors.join("; "))?;
        Self::finish_open(session, None, None, None)
    }

    /// Open an explicit AACE (`M4CE/1`) checked camera session.
    ///
    /// Fails closed before returning if config, manifest, identity, or checked
    /// event verification fails; never silently falls back to RACE.
    pub fn open_checked_aace(source: String, config: CameraAaceConfig) -> Result<Self, String> {
        config.validate()?;
        let mut session =
            AgeSession::open_lighting_env_modules(&[("main".into(), source)], "main")
                .map_err(|errors| errors.join("; "))?;
        let checker = M4CheckedEvents::new(
            &config.tool,
            &config.gen1,
            &config.state_root,
            config.identity.clone(),
        )
        .with_timeout_ms(config.timeout_ms);
        session
            .attach_checked(Box::new(checker))
            .map_err(|errors| errors.join("; "))?;
        if session.event_backend() != "aace-checked/ace-av" {
            return Err(format!(
                "aace.camera/wrong-backend: expected aace-checked/ace-av, got {}",
                session.event_backend()
            ));
        }
        let (components, body_gen) = session
            .checked_events()
            .ok_or_else(|| "aace.camera/missing-checked-events".to_owned())?;
        let component = components
            .first()
            .cloned()
            .ok_or_else(|| "aace.camera/empty-checked-components".to_owned())?;
        Self::finish_open(
            session,
            Some(config.identity),
            Some(component),
            Some(body_gen),
        )
    }

    fn finish_open(
        session: AgeSession,
        aace_identity: Option<CheckedIdentity>,
        checked_component: Option<String>,
        checked_body_generation: Option<u64>,
    ) -> Result<Self, String> {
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
            aace_identity,
            checked_component,
            checked_body_generation,
            dispatched_events: 0,
        })
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn witness(&self) -> CameraWitness {
        CameraWitness {
            event_backend: self.session.event_backend(),
            m4ce_witness: self.aace_identity.is_some(),
            producer_identity: self.aace_identity.clone(),
            checked_component: self.checked_component.clone(),
            checked_body_generation: self.checked_body_generation,
            dispatched_events: self.dispatched_events,
        }
    }

    pub fn click(&mut self) -> Result<(), String> {
        if self.aace_identity.is_some() {
            let ticket = self.session.dispatch_ticket();
            self.session
                .send_args_with_ticket(ticket, 0, &self.message, &[])
                .map_err(|errors| errors.join("; "))?;
        } else {
            self.session
                .send(&self.message)
                .map_err(|errors| errors.join("; "))?;
        }
        self.dispatched_events += 1;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn hex64(ch: char) -> String {
        std::iter::repeat(ch).take(64).collect()
    }

    #[test]
    fn aace_config_rejects_relative_missing_and_bad_identity() {
        let base = std::env::temp_dir().join(format!(
            "ui298-cam-cfg-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let gen1 = base.join("gen1");
        std::fs::create_dir_all(&gen1).unwrap();
        let tool = base.join("m4-checked-events.exe");
        std::fs::write(&tool, b"").unwrap();
        let state = base.join("state");

        // Missing compile.manifest
        let cfg = CameraAaceConfig {
            tool: tool.clone(),
            gen1: gen1.clone(),
            state_root: state.clone(),
            identity: CheckedIdentity {
                package: hex64('a'),
                compiler: hex64('b'),
            },
            timeout_ms: 10_000,
        };
        assert!(cfg.validate().unwrap_err().contains("missing-manifest"));

        std::fs::write(gen1.join("compile.manifest"), b"dummy").unwrap();
        assert!(cfg.validate().is_ok());

        // Relative tool path
        let mut rel = cfg.clone();
        rel.tool = PathBuf::from("rel/m4-checked-events.exe");
        assert!(rel.validate().unwrap_err().contains("invalid-tool"));

        // Bad hex identity
        let mut bad_id = cfg.clone();
        bad_id.identity.package = "BAD".into();
        assert!(bad_id.validate().unwrap_err().contains("invalid-identity"));

        // Bad timeout
        let mut bad_to = cfg;
        bad_to.timeout_ms = 0;
        assert!(bad_to.validate().unwrap_err().contains("invalid-timeout"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn default_camera_sample_reports_race_witness_without_m4ce() {
        let src = std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/plan169/camera.at"),
        )
        .unwrap();
        let mut cam = CameraSample::open(src).unwrap();
        let w0 = cam.witness();
        assert_eq!(w0.event_backend, "race/ace-av");
        assert!(!w0.m4ce_witness);
        assert_eq!(w0.dispatched_events, 0);
        cam.click().unwrap();
        assert_eq!(cam.pose().unwrap(), 1);
        assert_eq!(cam.witness().dispatched_events, 1);
    }
}
