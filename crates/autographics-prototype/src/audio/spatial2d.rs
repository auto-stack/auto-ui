//! Spatial 2D audio (`AudioStreamPlayer2D`, `AudioListener2D`) & Audio Bus effects (`W2D-8`).

use serde::{Deserialize, Serialize};

/// Logical mixer buses supporting hierarchical volume control & environment DSP presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioBus {
    Master,
    Bgm,
    Sfx,
    Ambience,
    Voice,
}

/// Environment DSP preset applied to a mixer bus (e.g., Spirit Cave echo vs outdoor Dry).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BusEffectPreset {
    #[default]
    Dry,
    CaveReverb,
    UnderwaterLowpass,
}

/// 2D listener point (typically camera center or player world position).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioListener2d {
    pub position: [f32; 2],
    /// Horizontal distance in world units where stereo panning saturates to `-1.0` / `+1.0`.
    pub pan_range: f32,
}

impl Default for AudioListener2d {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0],
            pan_range: 10.0,
        }
    }
}

/// World-space 2D audio emitter (`AudioStreamPlayer2D` equivalent).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioStreamPlayer2d {
    pub id: String,
    pub sound_key: String,
    pub position: [f32; 2],
    #[serde(default = "default_max_dist")]
    pub max_distance: f32,
    #[serde(default = "default_atten")]
    pub attenuation_exp: f32,
    #[serde(default = "default_base_vol")]
    pub base_volume: f64,
    #[serde(default = "default_sfx_bus")]
    pub bus: AudioBus,
}

fn default_max_dist() -> f32 {
    14.0
}
fn default_atten() -> f32 {
    1.5
}
fn default_base_vol() -> f64 {
    0.85
}
fn default_sfx_bus() -> AudioBus {
    AudioBus::Sfx
}

/// Evaluated spatial gain + stereo pan + effect tail produced for one emitter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialMixSample {
    pub volume: f64,
    pub pan: f64,
    pub in_range: bool,
    pub reverb_tail: bool,
}

/// Evaluates distance attenuation, stereo pan (`0.0 = left`, `0.5 = center`, `1.0 = right` in Kira / `-1..1` signed helper),
/// and bus effect attenuation deterministically.
pub fn evaluate_spatial_2d(
    emitter: &AudioStreamPlayer2d,
    listener: AudioListener2d,
    bus_gain: f64,
    effect: BusEffectPreset,
) -> SpatialMixSample {
    let dx = emitter.position[0] - listener.position[0];
    let dy = emitter.position[1] - listener.position[1];
    let dist = (dx * dx + dy * dy).sqrt();
    let max_d = emitter.max_distance.max(0.1);
    if dist >= max_d {
        return SpatialMixSample {
            volume: 0.0,
            pan: 0.0,
            in_range: false,
            reverb_tail: false,
        };
    }
    let atten = (1.0 - dist / max_d).clamp(0.0, 1.0).powf(emitter.attenuation_exp.max(0.2));
    let effect_mul = match effect {
        BusEffectPreset::Dry => 1.0,
        BusEffectPreset::CaveReverb => 1.08,
        BusEffectPreset::UnderwaterLowpass => 0.72,
    };
    let vol = (emitter.base_volume * f64::from(atten) * bus_gain * effect_mul).clamp(0.0, 1.5);
    let pan = f64::from((dx / listener.pan_range.max(0.5)).clamp(-1.0, 1.0));
    SpatialMixSample {
        volume: vol,
        pan,
        in_range: vol > 1e-4,
        reverb_tail: matches!(effect, BusEffectPreset::CaveReverb),
    }
}

/// Stateful per-frame 2D spatial stream handle tracking moving listeners/emitters (`W2D-14`).
#[derive(Clone, Debug, PartialEq)]
pub struct SpatialStreamHandle {
    pub emitter: AudioStreamPlayer2d,
    pub playing: bool,
    pub looping: bool,
    pub current_volume: f64,
    pub current_pan: f64,
    pub prev_dist: f32,
    pub doppler_pitch: f64,
}

impl SpatialStreamHandle {
    pub fn new(emitter: AudioStreamPlayer2d, looping: bool) -> Self {
        Self {
            emitter,
            playing: true,
            looping,
            current_volume: 0.0,
            current_pan: 0.0,
            prev_dist: -1.0,
            doppler_pitch: 1.0,
        }
    }

    pub fn update_spatial(
        &mut self,
        listener: AudioListener2d,
        dt: f32,
        bus_gain: f64,
        effect: BusEffectPreset,
    ) -> SpatialMixSample {
        let sample = evaluate_spatial_2d(&self.emitter, listener, bus_gain, effect);
        self.current_volume = sample.volume;
        self.current_pan = sample.pan;
        let dx = self.emitter.position[0] - listener.position[0];
        let dy = self.emitter.position[1] - listener.position[1];
        let dist = dx.hypot(dy);
        if self.prev_dist >= 0.0 && dt > 1e-4 {
            let radial_vel = (dist - self.prev_dist) / dt;
            // Subtle game-friendly Doppler factor centered at 1.0
            self.doppler_pitch = f64::from((1.0 - radial_vel * 0.015).clamp(0.85, 1.15));
        }
        self.prev_dist = dist;
        sample
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spatial_stream_handle_tracks_moving_listener_continuously() {
        let emitter = AudioStreamPlayer2d {
            id: "creek".into(),
            sound_key: "sfx_water".into(),
            position: [20.0, 10.0],
            max_distance: 10.0,
            attenuation_exp: 1.4,
            base_volume: 0.9,
            bus: AudioBus::Ambience,
        };
        let mut handle = SpatialStreamHandle::new(emitter, true);
        let far = handle.update_spatial(
            AudioListener2d { position: [12.0, 10.0], pan_range: 6.0 },
            0.05,
            1.0,
            BusEffectPreset::Dry,
        );
        let near = handle.update_spatial(
            AudioListener2d { position: [19.0, 10.0], pan_range: 6.0 },
            0.05,
            1.0,
            BusEffectPreset::Dry,
        );
        assert!(near.volume > far.volume * 3.0);
        assert!(handle.doppler_pitch > 1.0, "approaching listener should pitch slightly up");
    }
}
