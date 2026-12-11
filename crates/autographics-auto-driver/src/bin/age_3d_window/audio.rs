use std::path::{Component, Path};

use kira::manager::{AudioManager, AudioManagerSettings};
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use kira::sound::PlaybackRate;
use kira::tween::Tween;
use kira::Volume;

#[derive(serde::Deserialize)]
pub(super) struct SceneAudioManifest {
    primary: Option<String>,
    secondary: Option<String>,
    drive_loop: Option<String>,
}

pub(super) struct SceneAudio {
    manager: AudioManager,
    primary: Option<StaticSoundData>,
    secondary: Option<StaticSoundData>,
    motor: Option<StaticSoundHandle>,
}

impl SceneAudio {
    pub(super) fn load(
        project: &Path,
        manifest: &SceneAudioManifest,
    ) -> Result<Option<Self>, String> {
        let root = if project.file_name().is_some_and(|name| name == "src") {
            project.parent().unwrap_or(project)
        } else {
            project
        };
        let root = root.canonicalize().map_err(|error| error.to_string())?;
        let read = |relative: &Option<String>| -> Result<Option<StaticSoundData>, String> {
            let Some(relative) = relative else {
                return Ok(None);
            };
            let path = Path::new(relative);
            if path
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
            {
                return Err(format!("game.json: invalid local audio path {relative:?}"));
            }
            let path = root
                .join(path)
                .canonicalize()
                .map_err(|error| format!("audio {relative:?}: {error}"))?;
            if !path.starts_with(&root) {
                return Err(format!(
                    "game.json: audio path escapes the project {relative:?}"
                ));
            }
            StaticSoundData::from_file(path)
                .map(Some)
                .map_err(|error| format!("audio {relative:?}: {error}"))
        };
        let primary = read(&manifest.primary)?;
        let secondary = read(&manifest.secondary)?;
        let motor = read(&manifest.drive_loop)?;
        let mut manager = match AudioManager::new(AudioManagerSettings::default()) {
            Ok(manager) => manager,
            Err(error) => {
                eprintln!("Audio output unavailable: {error}");
                return Ok(None);
            }
        };
        let motor = motor
            .map(|data| manager.play(data.loop_region(..).volume(Volume::Amplitude(0.11))))
            .transpose()
            .map_err(|error| error.to_string())?;
        Ok(Some(Self {
            manager,
            primary,
            secondary,
            motor,
        }))
    }

    pub(super) fn fire(&mut self, secondary: bool) {
        let sound = if secondary {
            &self.secondary
        } else {
            &self.primary
        };
        if let Some(sound) = sound {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.38)));
        }
    }

    pub(super) fn drive(&mut self, speed: f32) {
        if let Some(motor) = &mut self.motor {
            let ratio = f64::from((speed.abs() / 22.0).clamp(0.0, 1.0));
            motor.set_playback_rate(PlaybackRate::Factor(0.75 + 1.65 * ratio), Tween::default());
            motor.set_volume(Volume::Amplitude(0.10 + 0.15 * ratio), Tween::default());
        }
    }
}
