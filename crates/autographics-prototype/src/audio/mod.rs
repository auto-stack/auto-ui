//! Shared game audio engine (`agp::audio`) built on `kira` 0.9.
//!
//! Provides looping background music (BGM), one-shot sound effects (SFX) with
//! playback rate variation, a dedicated dialogue voice track with automatic BGM
//! ducking, mute toggling, and safe `Silent` fallback when no hardware audio
//! output device is available.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;
use std::time::Duration;

use kira::manager::backend::mock::{MockBackend, MockBackendSettings};
use kira::manager::backend::DefaultBackend;
use kira::manager::{AudioManager, AudioManagerSettings};
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use kira::sound::PlaybackState;
use kira::tween::Tween;
use kira::Volume;

const VOICE_DUCK_FACTOR: f64 = 0.35;

enum BackendKind {
    Hardware(AudioManager<DefaultBackend>),
    Mock(AudioManager<MockBackend>),
    Silent,
}

impl BackendKind {
    fn play(&mut self, data: StaticSoundData) -> Result<Option<StaticSoundHandle>, String> {
        match self {
            Self::Hardware(mgr) => mgr
                .play(data)
                .map(Some)
                .map_err(|e| format!("kira play error: {e}")),
            Self::Mock(mgr) => mgr
                .play(data)
                .map(Some)
                .map_err(|e| format!("kira mock play error: {e}")),
            Self::Silent => Ok(None),
        }
    }
}

/// Shared game audio mixer for BGM, SFX, and NPC dialogue voice.
pub struct AudioEngine {
    backend: BackendKind,
    sounds: HashMap<String, StaticSoundData>,
    bgm_handle: Option<StaticSoundHandle>,
    bgm_base_volume: f64,
    voice_handle: Option<StaticSoundHandle>,
    muted: bool,
    ducked: bool,
}

impl AudioEngine {
    /// Initializes audio against the OS default output device, falling back to
    /// `Silent` mode if no device is present so headless runners remain usable.
    pub fn new_default() -> Self {
        let backend = match AudioManager::<DefaultBackend>::new(AudioManagerSettings::default()) {
            Ok(mgr) => BackendKind::Hardware(mgr),
            Err(err) => {
                eprintln!("agp::audio: audio device unavailable, running muted fallback: {err}");
                BackendKind::Silent
            }
        };
        Self::with_backend(backend)
    }

    /// Initializes a deterministic offline `MockBackend` for unit tests.
    pub fn new_mock(sample_rate: u32) -> Self {
        let mgr = AudioManager::<MockBackend>::new(AudioManagerSettings {
            backend_settings: MockBackendSettings { sample_rate },
            ..Default::default()
        })
        .expect("kira mock backend initialization");
        Self::with_backend(BackendKind::Mock(mgr))
    }

    fn with_backend(backend: BackendKind) -> Self {
        Self {
            backend,
            sounds: HashMap::new(),
            bgm_handle: None,
            bgm_base_volume: 0.36,
            voice_handle: None,
            muted: false,
            ducked: false,
        }
    }

    /// Returns true if an active hardware or mock audio mixer is available.
    pub fn is_available(&self) -> bool {
        !matches!(self.backend, BackendKind::Silent)
    }

    /// Decodes an audio file (`.wav`, `.ogg`, `.mp3`, `.flac`) from disk into memory.
    pub fn load_file(&mut self, key: impl Into<String>, path: &Path) -> Result<(), String> {
        let data = StaticSoundData::from_file(path)
            .map_err(|e| format!("load audio `{}`: {e}", path.display()))?;
        self.sounds.insert(key.into(), data);
        Ok(())
    }

    /// Decodes an audio asset from raw bytes in memory.
    pub fn load_bytes(&mut self, key: impl Into<String>, bytes: Vec<u8>) -> Result<(), String> {
        let data = StaticSoundData::from_cursor(Cursor::new(bytes))
            .map_err(|e| format!("decode audio bytes: {e}"))?;
        self.sounds.insert(key.into(), data);
        Ok(())
    }

    pub fn has_sound(&self, key: &str) -> bool {
        self.sounds.contains_key(key)
    }

    fn effective_bgm_volume(&self) -> Volume {
        if self.muted {
            return Volume::Amplitude(0.0);
        }
        let scale = if self.ducked { VOICE_DUCK_FACTOR } else { 1.0 };
        Volume::Amplitude((self.bgm_base_volume * scale).clamp(0.0, 1.5))
    }

    fn apply_bgm_volume(&mut self, duration_ms: u64) {
        let vol = self.effective_bgm_volume();
        if let Some(handle) = self.bgm_handle.as_mut() {
            handle.set_volume(
                vol,
                Tween {
                    duration: Duration::from_millis(duration_ms),
                    ..Default::default()
                },
            );
        }
    }

    /// Starts or cross-switches looping background music.
    pub fn play_bgm(&mut self, key: &str, volume: f64) -> Result<(), String> {
        if let Some(mut prev) = self.bgm_handle.take() {
            prev.stop(Tween {
                duration: Duration::from_millis(150),
                ..Default::default()
            });
        }
        self.bgm_base_volume = volume.clamp(0.0, 1.5);
        let data = self
            .sounds
            .get(key)
            .cloned()
            .ok_or_else(|| format!("unknown bgm key `{key}`"))?;
        let data = data.loop_region(..).volume(self.effective_bgm_volume());
        self.bgm_handle = self.backend.play(data)?;
        Ok(())
    }

    /// Smoothly updates BGM base volume while preserving mute and ducking state.
    pub fn set_bgm_volume(&mut self, volume: f64) {
        self.bgm_base_volume = volume.clamp(0.0, 1.5);
        self.apply_bgm_volume(250);
    }

    /// Plays a one-shot sound effect with amplitude and playback rate (`1.0` normal).
    pub fn play_sfx(&mut self, key: &str, volume: f64, playback_rate: f64) -> Result<(), String> {
        if self.muted {
            return Ok(());
        }
        let data = self
            .sounds
            .get(key)
            .cloned()
            .ok_or_else(|| format!("unknown sfx key `{key}`"))?;
        let data = data
            .volume(Volume::Amplitude(volume.clamp(0.0, 1.5)))
            .playback_rate(playback_rate.clamp(0.5, 2.0));
        let _ = self.backend.play(data)?;
        Ok(())
    }

    /// Plays dialogue voice on the dedicated voice channel, stopping any prior line
    /// and ducking BGM volume until the line finishes or `stop_voice` is called.
    pub fn play_voice(&mut self, key: &str, volume: f64) -> Result<(), String> {
        if let Some(mut prev) = self.voice_handle.take() {
            prev.stop(Tween {
                duration: Duration::from_millis(80),
                ..Default::default()
            });
        }
        if self.muted {
            self.ducked = false;
            return Ok(());
        }
        let data = self
            .sounds
            .get(key)
            .cloned()
            .ok_or_else(|| format!("unknown voice key `{key}`"))?;
        let data = data.volume(Volume::Amplitude(volume.clamp(0.0, 1.5)));
        self.voice_handle = self.backend.play(data)?;
        self.ducked = self.voice_handle.is_some();
        self.apply_bgm_volume(180);
        Ok(())
    }

    /// Stops any active dialogue voice line and restores BGM volume.
    pub fn stop_voice(&mut self) {
        if let Some(mut handle) = self.voice_handle.take() {
            handle.stop(Tween {
                duration: Duration::from_millis(100),
                ..Default::default()
            });
        }
        if self.ducked {
            self.ducked = false;
            self.apply_bgm_volume(220);
        }
    }

    /// Toggles global audio mute (also stops active voice lines when muting).
    pub fn toggle_mute(&mut self) -> bool {
        self.muted = !self.muted;
        if self.muted {
            self.stop_voice();
        }
        self.apply_bgm_volume(120);
        self.muted
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    pub fn is_ducked(&self) -> bool {
        self.ducked
    }

    /// Polls playback completion on the voice channel to release BGM ducking.
    pub fn update(&mut self) {
        let finished = self
            .voice_handle
            .as_ref()
            .is_some_and(|h| h.state() == PlaybackState::Stopped);
        if finished {
            self.voice_handle = None;
            if self.ducked {
                self.ducked = false;
                self.apply_bgm_volume(220);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_wav_bytes(sample_rate: u32, num_samples: usize) -> Vec<u8> {
        let data_bytes = (num_samples * 2) as u32;
        let riff_size = 36 + data_bytes;
        let byte_rate = sample_rate * 2;
        let mut out = Vec::with_capacity(44 + data_bytes as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_size.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..num_samples {
            let phase = (i as f32) * 440.0 * std::f32::consts::TAU / (sample_rate as f32);
            let s = (phase.sin() * 8000.0) as i16;
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    #[test]
    fn audio_engine_loads_wav_and_plays_bgm_sfx_voice() {
        let mut eng = AudioEngine::new_mock(44100);
        assert!(eng.is_available());
        eng.load_bytes("bgm", synthetic_wav_bytes(22050, 4410))
            .expect("load bgm");
        eng.load_bytes("step", synthetic_wav_bytes(22050, 1100))
            .expect("load sfx");
        eng.load_bytes("voice", synthetic_wav_bytes(22050, 4410))
            .expect("load voice");
        assert!(eng.has_sound("bgm"));
        assert!(eng.has_sound("step"));
        assert!(eng.has_sound("voice"));

        eng.play_bgm("bgm", 0.4).expect("play bgm");
        eng.play_sfx("step", 0.6, 1.05).expect("play sfx");
        eng.play_voice("voice", 0.9).expect("play voice");
        eng.update();
    }

    #[test]
    fn voice_ducks_bgm_and_mute_toggles_cleanly() {
        let mut eng = AudioEngine::new_mock(44100);
        eng.load_bytes("bgm", synthetic_wav_bytes(22050, 4410)).unwrap();
        eng.load_bytes("voice", synthetic_wav_bytes(22050, 4410)).unwrap();
        eng.play_bgm("bgm", 0.4).unwrap();
        assert!(!eng.is_ducked());

        eng.play_voice("voice", 0.9).unwrap();
        assert!(eng.is_ducked());

        eng.stop_voice();
        assert!(!eng.is_ducked());

        assert!(eng.toggle_mute());
        assert!(eng.is_muted());
        assert!(!eng.toggle_mute());
        assert!(!eng.is_muted());
    }
}
