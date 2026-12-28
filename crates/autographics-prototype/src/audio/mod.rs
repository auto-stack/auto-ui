//! Shared game audio engine (`agp::audio`) built on `kira` 0.9.
//!
//! Provides looping background music (BGM), one-shot sound effects (SFX) with
//! playback rate variation, a dedicated dialogue voice track with automatic BGM
//! ducking, mute toggling, and safe `Silent` fallback when no hardware audio
//! output device is available.

pub mod dsp;
pub mod layered_bgm;
pub mod spatial2d;

pub use dsp::{
    measure_lpf_attenuation_db, measure_reverb_tail_rms, rms_energy, AudioBusGraph, BiquadFilter,
    BiquadKind, FreeverbReverb, PeakLimiter,
};
pub use layered_bgm::{BgmLayerSpec, LayeredBgmMixer, LayeredBgmState, SfxRandomizerPool, SurfaceAudioMap};
pub use spatial2d::{
    evaluate_spatial_2d, AudioBus, AudioListener2d, AudioStreamPlayer2d, BusEffectPreset,
    SpatialMixSample, SpatialStreamHandle,
};

use std::collections::{BTreeMap, HashMap};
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
    duck_factor: f64,
    duck_hold_sec: f32,
    bus_volumes: BTreeMap<AudioBus, f64>,
    bus_effects: BTreeMap<AudioBus, BusEffectPreset>,
    pub dsp_graph: AudioBusGraph,
    pub spatial_streams: BTreeMap<String, SpatialStreamHandle>,
    pub layered_bgm: LayeredBgmMixer,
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
        let mut bus_volumes = BTreeMap::new();
        for b in [
            AudioBus::Master,
            AudioBus::Bgm,
            AudioBus::Sfx,
            AudioBus::Ambience,
            AudioBus::Voice,
        ] {
            bus_volumes.insert(b, 1.0);
        }
        Self {
            backend,
            sounds: HashMap::new(),
            bgm_handle: None,
            bgm_base_volume: 0.36,
            voice_handle: None,
            muted: false,
            ducked: false,
            duck_factor: 1.0,
            duck_hold_sec: 0.0,
            bus_volumes,
            bus_effects: BTreeMap::new(),
            dsp_graph: AudioBusGraph::new(44100),
            spatial_streams: BTreeMap::new(),
            layered_bgm: LayeredBgmMixer::new(),
        }
    }

    pub fn step_layered_bgm(&mut self, dt: f32) -> BTreeMap<String, f32> {
        self.layered_bgm.step(dt)
    }

    pub fn set_bus_volume(&mut self, bus: AudioBus, gain: f64) {
        self.bus_volumes.insert(bus, gain.clamp(0.0, 2.0));
        if matches!(bus, AudioBus::Master | AudioBus::Bgm) {
            self.apply_bgm_volume(120);
        }
    }

    pub fn bus_volume(&self, bus: AudioBus) -> f64 {
        self.bus_volumes.get(&bus).copied().unwrap_or(1.0)
    }

    pub fn set_bus_effect(&mut self, bus: AudioBus, preset: BusEffectPreset) {
        self.bus_effects.insert(bus, preset);
    }

    pub fn bus_effect(&self, bus: AudioBus) -> BusEffectPreset {
        self.bus_effects.get(&bus).copied().unwrap_or(BusEffectPreset::Dry)
    }

    pub fn effective_bus_gain(&self, bus: AudioBus) -> f64 {
        let master = self.bus_volume(AudioBus::Master);
        if bus == AudioBus::Master {
            master
        } else {
            master * self.bus_volume(bus)
        }
    }

    /// Plays a spatial 2D SFX emitter relative to `listener`, computing distance attenuation,
    /// Kira stereo panning (`-1..+1` mapped to `0..1`), and cave reverb tail tap when active.
    pub fn play_sfx_spatial(
        &mut self,
        emitter: &AudioStreamPlayer2d,
        listener: AudioListener2d,
        playback_rate: f64,
    ) -> Result<SpatialMixSample, String> {
        let bus_gain = self.effective_bus_gain(emitter.bus);
        let effect = self.bus_effect(emitter.bus);
        let sample = evaluate_spatial_2d(emitter, listener, bus_gain, effect);
        if self.muted || !sample.in_range {
            return Ok(sample);
        }
        let data = self
            .sounds
            .get(&emitter.sound_key)
            .cloned()
            .ok_or_else(|| format!("unknown spatial sound key `{}`", emitter.sound_key))?;
        let kira_pan = (sample.pan * 0.5 + 0.5).clamp(0.0, 1.0);
        let main = data
            .clone()
            .volume(Volume::Amplitude(sample.volume))
            .panning(kira_pan)
            .playback_rate(playback_rate.clamp(0.5, 2.0));
        let _ = self.backend.play(main)?;
        if sample.reverb_tail {
            let tail = data
                .start_time(kira::StartTime::Delayed(Duration::from_millis(75)))
                .volume(Volume::Amplitude((sample.volume * 0.34).clamp(0.0, 1.5)))
                .panning((1.0 - kira_pan * 0.3).clamp(0.0, 1.0))
                .playback_rate((playback_rate * 0.94).clamp(0.5, 2.0));
            let _ = self.backend.play(tail)?;
        }
        Ok(sample)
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

    /// Transfer decoded samples without re-reading files or moving device handles.
    /// The previous bank on this mixer is replaced. Active voices are unaffected.
    pub fn take_sound_bank_from(&mut self, other: &mut Self) {
        self.sounds = std::mem::take(&mut other.sounds);
    }

    pub fn has_sound(&self, key: &str) -> bool {
        self.sounds.contains_key(key)
    }

    fn effective_bgm_volume(&self) -> Volume {
        if self.muted {
            return Volume::Amplitude(0.0);
        }
        let voice_s = if self.ducked { VOICE_DUCK_FACTOR } else { 1.0 };
        let scale = (voice_s * self.duck_factor).clamp(0.0, 1.0);
        Volume::Amplitude((self.bgm_base_volume * scale).clamp(0.0, 1.5))
    }

    pub fn set_bgm_ducking(&mut self, factor: f64, hold_sec: f32) {
        self.duck_factor = factor.clamp(0.05, 1.0);
        self.duck_hold_sec = hold_sec.max(0.0);
        self.apply_bgm_volume(90);
    }

    pub fn bgm_duck_gain(&self) -> f64 {
        self.duck_factor
    }

    pub fn step_audio_dynamics(&mut self, dt: f32) {
        let dt = dt.max(0.0);
        self.layered_bgm.step(dt);
        if self.duck_hold_sec > 0.0 {
            self.duck_hold_sec = (self.duck_hold_sec - dt).max(0.0);
        } else if (self.duck_factor - 1.0).abs() > 1e-3 {
            self.duck_factor = (self.duck_factor + dt as f64 * 1.6).min(1.0);
            self.apply_bgm_volume(60);
        }
    }

    pub fn play_sfx_randomized(
        &mut self,
        pool: &mut SfxRandomizerPool,
        base_volume: f64,
    ) -> Result<Option<String>, String> {
        let Some((key, pitch, vol_s)) = pool.pick() else {
            return Ok(None);
        };
        let eff_vol = base_volume * vol_s * self.effective_bus_gain(AudioBus::Sfx);
        let _ = self.play_sfx(&key, eff_vol, pitch);
        Ok(Some(key))
    }

    pub fn trigger_stinger(
        &mut self,
        key: &str,
        duck_factor: f64,
        hold_sec: f32,
    ) -> Result<(), String> {
        self.set_bgm_ducking(duck_factor, hold_sec);
        let eff_vol = self.effective_bus_gain(AudioBus::Sfx).max(0.5);
        let _ = self.play_sfx(key, eff_vol, 1.0);
        Ok(())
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

    pub fn set_bgm_volume(&mut self, volume: f64) {
        self.bgm_base_volume = volume.clamp(0.0, 1.5);
        self.apply_bgm_volume(250);
    }

    pub fn crossfade_bgm(&mut self, key: &str, volume: f64, duration_ms: u64) -> Result<(), String> {
        if let Some(mut prev) = self.bgm_handle.take() {
            prev.stop(Tween {
                duration: Duration::from_millis(duration_ms.max(40)),
                ..Default::default()
            });
        }
        self.bgm_base_volume = volume.clamp(0.0, 1.5);
        let data = self
            .sounds
            .get(key)
            .cloned()
            .ok_or_else(|| format!("unknown bgm key `{key}`"))?;
        let data = data.loop_region(..).volume(Volume::Amplitude(0.001));
        self.bgm_handle = self.backend.play(data)?;
        self.apply_bgm_volume(duration_ms.max(40));
        Ok(())
    }

    pub fn step_spatial_streams(
        &mut self,
        listener: AudioListener2d,
        dt: f32,
    ) -> Vec<(String, f32, f32)> {
        let master = self.bus_volumes.get(&AudioBus::Master).copied().unwrap_or(1.0);
        let mut results = Vec::new();
        for (id, sh) in &mut self.spatial_streams {
            let bus = sh.emitter.bus;
            let gain = if bus == AudioBus::Master {
                master
            } else {
                master * self.bus_volumes.get(&bus).copied().unwrap_or(1.0)
            };
            let eff = self
                .bus_effects
                .get(&bus)
                .copied()
                .unwrap_or(BusEffectPreset::Dry);
            let sample = sh.update_spatial(listener, dt, gain, eff);
            results.push((id.clone(), sample.volume as f32, sample.pan as f32));
        }
        results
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

    #[test]
    fn spatial2d_attenuation_pan_and_cave_reverb_tail_work_on_mock_backend() {
        let mut eng = AudioEngine::new_mock(44100);
        eng.load_bytes("chime", synthetic_wav_bytes(22050, 1100))
            .unwrap();
        eng.set_bus_volume(AudioBus::Sfx, 0.8);
        eng.set_bus_effect(AudioBus::Sfx, BusEffectPreset::CaveReverb);

        let listener = AudioListener2d {
            position: [10.0, 5.0],
            pan_range: 8.0,
        };
        let left = AudioStreamPlayer2d {
            id: "creek_l".into(),
            sound_key: "chime".into(),
            position: [4.0, 5.0],
            max_distance: 12.0,
            attenuation_exp: 1.5,
            base_volume: 1.0,
            bus: AudioBus::Sfx,
        };
        let right_far = AudioStreamPlayer2d {
            id: "creek_r".into(),
            sound_key: "chime".into(),
            position: [19.0, 5.0],
            max_distance: 12.0,
            attenuation_exp: 1.5,
            base_volume: 1.0,
            bus: AudioBus::Sfx,
        };
        let s_l = eng.play_sfx_spatial(&left, listener, 1.0).unwrap();
        let s_r = eng.play_sfx_spatial(&right_far, listener, 1.0).unwrap();
        assert!(s_l.in_range && s_l.reverb_tail);
        assert!(s_l.pan < -0.5, "expected negative left pan, got {}", s_l.pan);
        assert!(s_r.pan > 0.8, "expected positive right pan, got {}", s_r.pan);
        assert!(s_l.volume > s_r.volume);
    }

    #[test]
    fn p10_sfx_randomizer_ducking_and_beat_quantized_bgm() {
        let mut eng = AudioEngine::new_mock(44100);
        eng.load_bytes("bgm", synthetic_wav_bytes(22050, 4410)).unwrap();
        eng.load_bytes("step_a", synthetic_wav_bytes(22050, 800)).unwrap();
        eng.load_bytes("step_b", synthetic_wav_bytes(22050, 800)).unwrap();
        eng.load_bytes("stinger", synthetic_wav_bytes(22050, 800)).unwrap();
        eng.play_bgm("bgm", 0.5).unwrap();
        eng.layered_bgm.add_layer("explore", "bgm", 1.0);
        eng.layered_bgm.add_layer("combat", "bgm", 0.0);
        eng.layered_bgm.set_bpm(120.0); // 1 beat = 0.5s
        eng.layered_bgm.queue_beat_transition(&[("explore", 0.0), ("combat", 1.0)], 0.1);

        let mut pool = SfxRandomizerPool::new(
            vec!["step_a".into(), "step_b".into()],
            0.1,
            0.05,
        );
        let first = eng.play_sfx_randomized(&mut pool, 0.8).unwrap().unwrap();
        let second = eng.play_sfx_randomized(&mut pool, 0.8).unwrap().unwrap();
        assert_ne!(first, second);

        eng.trigger_stinger("stinger", 0.35, 0.2).unwrap();
        assert!((eng.bgm_duck_gain() - 0.35).abs() < 1e-4);

        // Advance past beat (0.5s) and hold (0.2s) -> duck recovers toward 1.0 and beat transition runs
        for _ in 0..8 {
            eng.step_audio_dynamics(0.1);
        }
        assert!(eng.bgm_duck_gain() > 0.85, "expected duck gain recovery, got {}", eng.bgm_duck_gain());
        assert!(eng.layered_bgm.weights()["combat"] > 0.8);
    }
}
