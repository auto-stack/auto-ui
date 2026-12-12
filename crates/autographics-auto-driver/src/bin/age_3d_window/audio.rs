use std::path::{Component, Path};

use kira::manager::{AudioManager, AudioManagerSettings};
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use kira::sound::PlaybackRate;
use kira::tween::Tween;
use kira::Volume;

#[derive(Clone, Default, serde::Deserialize)]
pub(super) struct SceneAudioManifest {
    #[serde(default, alias = "fire")]
    primary: Option<String>,
    #[serde(default)]
    secondary: Option<String>,
    #[serde(default)]
    drive_loop: Option<String>,
    #[serde(default)]
    drift_loop: Option<String>,
    #[serde(default)]
    boost: Option<String>,
    #[serde(default)]
    checkpoint: Option<String>,
    #[serde(default)]
    collision: Option<String>,
    #[serde(default)]
    countdown: Option<String>,
    #[serde(default)]
    finish: Option<String>,
    #[serde(default)]
    hit: Option<String>,
    #[serde(default)]
    crit: Option<String>,
    #[serde(default)]
    reload: Option<String>,
    #[serde(default)]
    damage: Option<String>,
    #[serde(default)]
    pickup: Option<String>,
    #[serde(default)]
    enemy_fire: Option<String>,
    #[serde(default)]
    victory: Option<String>,
    #[serde(default)]
    defeat: Option<String>,
    #[serde(default)]
    slash: Option<String>,
    #[serde(default)]
    qi_wave: Option<String>,
    #[serde(default)]
    dash: Option<String>,
    #[serde(default)]
    boss_warn: Option<String>,
    #[serde(default)]
    mine: Option<String>,
    #[serde(default)]
    place: Option<String>,
    #[serde(default)]
    slot: Option<String>,
    #[serde(default)]
    grenade: Option<String>,
    #[serde(default)]
    knife: Option<String>,
    #[serde(default)]
    drop_weapon: Option<String>,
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
    hit: Option<StaticSoundData>,
    crit: Option<StaticSoundData>,
    reload: Option<StaticSoundData>,
    damage: Option<StaticSoundData>,
    pickup: Option<StaticSoundData>,
    enemy_fire: Option<StaticSoundData>,
    victory: Option<StaticSoundData>,
    defeat: Option<StaticSoundData>,
    slash: Option<StaticSoundData>,
    qi_wave: Option<StaticSoundData>,
    dash: Option<StaticSoundData>,
    boss_warn: Option<StaticSoundData>,
    mine: Option<StaticSoundData>,
    place: Option<StaticSoundData>,
    slot: Option<StaticSoundData>,
    grenade: Option<StaticSoundData>,
    knife: Option<StaticSoundData>,
    drop_weapon: Option<StaticSoundData>,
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
        let hit = read(&manifest.hit)?;
        let crit = read(&manifest.crit)?;
        let reload = read(&manifest.reload)?;
        let damage = read(&manifest.damage)?;
        let pickup = read(&manifest.pickup)?;
        let enemy_fire = read(&manifest.enemy_fire)?;
        let victory = read(&manifest.victory)?;
        let defeat = read(&manifest.defeat)?;
        let slash = read(&manifest.slash)?;
        let qi_wave = read(&manifest.qi_wave)?;
        let dash = read(&manifest.dash)?;
        let boss_warn = read(&manifest.boss_warn)?;
        let mine = read(&manifest.mine)?;
        let place = read(&manifest.place)?;
        let slot = read(&manifest.slot)?;
        let grenade = read(&manifest.grenade)?;
        let knife = read(&manifest.knife)?;
        let drop_weapon = read(&manifest.drop_weapon)?;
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
            hit,
            crit,
            reload,
            damage,
            pickup,
            enemy_fire,
            victory,
            defeat,
            slash,
            qi_wave,
            dash,
            boss_warn,
            mine,
            place,
            slot,
            grenade,
            knife,
            drop_weapon,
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

    pub(super) fn play_hit(&mut self, crit: bool) {
        let target = if crit { &self.crit } else { &self.hit };
        if let Some(sound) = target.as_ref().or(self.hit.as_ref()) {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(if crit { 0.42 } else { 0.34 })));
        }
    }

    pub(super) fn play_reload(&mut self) {
        if let Some(sound) = &self.reload {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.32)));
        }
    }

    pub(super) fn play_damage(&mut self) {
        if let Some(sound) = &self.damage {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.36)));
        }
    }

    pub(super) fn play_pickup(&mut self) {
        if let Some(sound) = &self.pickup {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.36)));
        }
    }

    pub(super) fn play_enemy_fire(&mut self) {
        if let Some(sound) = &self.enemy_fire {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.24)));
        }
    }

    pub(super) fn play_victory(&mut self) {
        if let Some(sound) = &self.victory {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.44)));
        }
    }

    pub(super) fn play_defeat(&mut self) {
        if let Some(sound) = &self.defeat {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.42)));
        }
    }

    pub(super) fn play_slash(&mut self, finisher: bool) {
        if let Some(sound) = &self.slash {
            let mut inst = sound.volume(Volume::Amplitude(if finisher { 0.44 } else { 0.34 }));
            if finisher {
                inst = inst.playback_rate(PlaybackRate::Factor(0.84));
            }
            let _ = self.manager.play(inst);
        }
    }

    pub(super) fn play_qi_wave(&mut self) {
        if let Some(sound) = &self.qi_wave {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.42)));
        }
    }

    pub(super) fn play_dash(&mut self) {
        if let Some(sound) = &self.dash {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.32)));
        }
    }

    pub(super) fn play_boss_warn(&mut self) {
        if let Some(sound) = &self.boss_warn {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.38)));
        }
    }

    pub(super) fn play_mine(&mut self) {
        if let Some(sound) = self.mine.as_ref().or(self.hit.as_ref()) {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.36)));
        }
    }

    pub(super) fn play_place(&mut self, lantern: bool) {
        let sound = if lantern {
            self.pickup.as_ref().or(self.place.as_ref())
        } else {
            self.place.as_ref().or(self.pickup.as_ref())
        };
        if let Some(sound) = sound {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.34)));
        }
    }

    pub(super) fn play_slot(&mut self) {
        if let Some(sound) = self.slot.as_ref().or(self.reload.as_ref()) {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.26)));
        }
    }

    pub(super) fn play_grenade(&mut self) {
        if let Some(sound) = self
            .grenade
            .as_ref()
            .or(self.enemy_fire.as_ref())
            .or(self.damage.as_ref())
        {
            let _ = self.manager.play(sound.volume(Volume::Amplitude(0.46)));
        }
    }

    pub(super) fn play_knife(&mut self, heavy: bool) {
        if let Some(sound) = self
            .knife
            .as_ref()
            .or(self.slash.as_ref())
            .or(self.primary.as_ref())
        {
            let mut inst = sound.volume(Volume::Amplitude(if heavy { 0.42 } else { 0.32 }));
            if heavy {
                inst = inst.playback_rate(PlaybackRate::Factor(0.82));
            }
            let _ = self.manager.play(inst);
        }
    }

    pub(super) fn play_drop(&mut self) {
        if let Some(sound) = self
            .drop_weapon
            .as_ref()
            .or(self.reload.as_ref())
        {
            let _ = self
                .manager
                .play(sound.volume(Volume::Amplitude(0.30)).playback_rate(PlaybackRate::Factor(0.78)));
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
            drift_loop: Some("../escape.wav".into()),
            ..Default::default()
        };
        let err = SceneAudio::load(&temp, &manifest).err().expect("reject traversal");
        assert!(err.contains("invalid local audio path"));
        let _ = std::fs::remove_dir_all(&temp);
    }
}
