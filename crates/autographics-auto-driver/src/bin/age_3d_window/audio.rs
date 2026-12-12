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
    drift_loop: Option<String>,
    boost: Option<String>,
    checkpoint: Option<String>,
    collision: Option<String>,
    countdown: Option<String>,
    finish: Option<String>,
}

pub(super) struct SceneAudio {
    manager: AudioManager,
    primary: Option<StaticSoundData>,
    secondary: Option<StaticSoundData>,
    motor: Option<StaticSoundHandle>,
    drift: Option<StaticSoundHandle>,
    boost: Option<StaticSoundData>,
    checkpoint: Option<StaticSoundData>,
    collision: Option<StaticSoundData>,
    countdown: Option<StaticSoundData>,
    finish: Option<StaticSoundData>,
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
        let drift = read(&manifest.drift_loop)?;
        let boost = read(&manifest.boost)?;
        let checkpoint = read(&manifest.checkpoint)?;
        let collision = read(&manifest.collision)?;
        let countdown = read(&manifest.countdown)?;
        let finish = read(&manifest.finish)?;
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
        let drift = drift
            .map(|data| manager.play(data.loop_region(..).volume(Volume::Amplitude(0.0))))
            .transpose()
            .map_err(|error| error.to_string())?;
        Ok(Some(Self {
            manager,
            primary,
            secondary,
            motor,
            drift,
            boost,
            checkpoint,
            collision,
            countdown,
            finish,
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
            let ratio = f64::from((speed.abs() / 26.0).clamp(0.0, 1.0));
            motor.set_playback_rate(PlaybackRate::Factor(0.75 + 1.75 * ratio), Tween::default());
            motor.set_volume(Volume::Amplitude(0.08 + 0.14 * ratio), Tween::default());
        }
    }

    pub(super) fn drive_geared(&mut self, speed: f32, gear: u8, rpm_norm: f32) {
        if let Some(motor) = &mut self.motor {
            let rpm = f64::from(rpm_norm.clamp(0.0, 1.0));
            let gear_idx = f64::from(gear.clamp(1, 5).saturating_sub(1));
            let rev = if speed.abs() < 0.3 { 0.0 } else { rpm };
            let pitch = 0.78 + 1.05 * rev + 0.05 * gear_idx;
            let vol = 0.08 + 0.14 * (0.35 + 0.65 * rev);
            motor.set_playback_rate(PlaybackRate::Factor(pitch), Tween::default());
            motor.set_volume(Volume::Amplitude(vol), Tween::default());
        }
    }

    pub(super) fn update_drift(&mut self, drift_ratio: f32) {
        if let Some(drift) = &mut self.drift {
            let ratio = f64::from(drift_ratio.clamp(0.0, 1.0));
            let vol = if ratio > 0.05 { 0.04 + 0.18 * ratio } else { 0.0 };
            drift.set_playback_rate(PlaybackRate::Factor(0.92 + 0.35 * ratio), Tween::default());
            drift.set_volume(Volume::Amplitude(vol), Tween::default());
        }
    }

    pub(super) fn play_boost(&mut self) {
        if let Some(sound) = &self.boost {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.36)));
        }
    }

    pub(super) fn play_checkpoint(&mut self) {
        if let Some(sound) = &self.checkpoint {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.32)));
        }
    }

    pub(super) fn play_collision(&mut self) {
        if let Some(sound) = &self.collision {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.34)));
        }
    }

    pub(super) fn play_countdown(&mut self, go: bool) {
        if let Some(sound) = &self.countdown {
            let mut inst = sound.volume(Volume::Amplitude(if go { 0.42 } else { 0.28 }));
            if go {
                inst = inst.playback_rate(PlaybackRate::Factor(1.48));
            }
            let _ = self.manager.play(inst);
        }
    }

    pub(super) fn play_finish(&mut self) {
        if let Some(sound) = &self.finish {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.42)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_parent_traversal_in_audio_manifest() {
        let temp = std::env::temp_dir().join("age_audio_test_root");
        let _ = std::fs::create_dir_all(&temp);
        let manifest = SceneAudioManifest {
            primary: None,
            secondary: None,
            drive_loop: None,
            drift_loop: Some("../escape.wav".into()),
            boost: None,
            checkpoint: None,
            collision: None,
            countdown: None,
            finish: None,
        };
        let err = SceneAudio::load(&temp, &manifest).err().expect("reject traversal");
        assert!(err.contains("invalid local audio path"));
        let _ = std::fs::remove_dir_all(&temp);
    }
}
