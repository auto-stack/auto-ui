//! Real-time streaming Audio DSP chain: `BiquadFilter` (LPF/HPF/EQ), `FreeverbReverb`,
//! `PeakLimiter`, and hierarchical `AudioBusGraph` (`W2D-14` / `D-2D-12`).

use std::collections::BTreeMap;
use std::f32::consts::PI;

use super::spatial2d::{AudioBus, BusEffectPreset};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BiquadKind {
    LowPass,
    HighPass,
    PeakingEq { gain_db: f32 },
}

#[derive(Clone, Debug)]
pub struct BiquadFilter {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1_l: f32,
    z2_l: f32,
    z1_r: f32,
    z2_r: f32,
}

impl BiquadFilter {
    pub fn new(kind: BiquadKind, sample_rate: f32, cutoff_hz: f32, q: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let f0 = cutoff_hz.clamp(20.0, sr * 0.45);
        let q = q.clamp(0.2, 12.0);
        let w0 = 2.0 * PI * f0 / sr;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);

        let (b0, b1, b2, a0, a1, a2) = match kind {
            BiquadKind::LowPass => (
                (1.0 - cos_w0) * 0.5,
                1.0 - cos_w0,
                (1.0 - cos_w0) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            BiquadKind::HighPass => (
                (1.0 + cos_w0) * 0.5,
                -(1.0 + cos_w0),
                (1.0 + cos_w0) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            BiquadKind::PeakingEq { gain_db } => {
                let amp = 10.0f32.powf(gain_db / 40.0);
                (
                    1.0 + alpha * amp,
                    -2.0 * cos_w0,
                    1.0 - alpha * amp,
                    1.0 + alpha / amp,
                    -2.0 * cos_w0,
                    1.0 - alpha / amp,
                )
            }
        };
        let inv_a0 = 1.0 / a0.max(1e-6);
        Self {
            b0: b0 * inv_a0,
            b1: b1 * inv_a0,
            b2: b2 * inv_a0,
            a1: a1 * inv_a0,
            a2: a2 * inv_a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    pub fn new_lowpass(sample_rate: f32, cutoff_hz: f32, q: f32) -> Self {
        Self::new(BiquadKind::LowPass, sample_rate, cutoff_hz, q)
    }

    pub fn new_highpass(sample_rate: f32, cutoff_hz: f32, q: f32) -> Self {
        Self::new(BiquadKind::HighPass, sample_rate, cutoff_hz, q)
    }

    #[inline]
    fn step_sample(x: f32, b0: f32, b1: f32, b2: f32, a1: f32, a2: f32, z1: &mut f32, z2: &mut f32) -> f32 {
        let y = b0 * x + *z1;
        *z1 = b1 * x - a1 * y + *z2;
        *z2 = b2 * x - a2 * y;
        y
    }

    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            *l = Self::step_sample(*l, self.b0, self.b1, self.b2, self.a1, self.a2, &mut self.z1_l, &mut self.z2_l);
            *r = Self::step_sample(*r, self.b0, self.b1, self.b2, self.a1, self.a2, &mut self.z1_r, &mut self.z2_r);
        }
    }
}

#[derive(Clone, Debug)]
struct CombLine {
    buf: Vec<f32>,
    idx: usize,
    filter_store: f32,
    feedback: f32,
    damp: f32,
}

impl CombLine {
    fn new(len: usize, feedback: f32, damp: f32) -> Self {
        Self {
            buf: vec![0.0; len.max(16)],
            idx: 0,
            filter_store: 0.0,
            feedback,
            damp,
        }
    }

    fn process(&mut self, input: f32) -> f32 {
        let out = self.buf[self.idx];
        self.filter_store = out * (1.0 - self.damp) + self.filter_store * self.damp;
        self.buf[self.idx] = input + self.filter_store * self.feedback;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
}

#[derive(Clone, Debug)]
struct AllpassLine {
    buf: Vec<f32>,
    idx: usize,
}

impl AllpassLine {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(8)],
            idx: 0,
        }
    }

    fn process(&mut self, input: f32) -> f32 {
        let buffered = self.buf[self.idx];
        let out = -input + buffered;
        self.buf[self.idx] = input + buffered * 0.5;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
}

/// Stereo Freeverb (4 parallel damped comb filters + 2 series allpass diffusers per channel).
#[derive(Clone, Debug)]
pub struct FreeverbReverb {
    combs_l: [CombLine; 4],
    combs_r: [CombLine; 4],
    allpass_l: [AllpassLine; 2],
    allpass_r: [AllpassLine; 2],
}

impl FreeverbReverb {
    pub fn new(sample_rate: f32, room_size: f32, damp: f32) -> Self {
        let scale = (sample_rate.max(8000.0) / 44100.0).max(0.25);
        let fb = (0.72 + room_size.clamp(0.0, 1.0) * 0.22).min(0.95);
        let d = damp.clamp(0.05, 0.85);
        let mk_c = |n: usize| CombLine::new(((n as f32) * scale).round() as usize, fb, d);
        let mk_a = |n: usize| AllpassLine::new(((n as f32) * scale).round() as usize);
        Self {
            combs_l: [mk_c(1116), mk_c(1188), mk_c(1277), mk_c(1356)],
            combs_r: [mk_c(1139), mk_c(1211), mk_c(1300), mk_c(1379)],
            allpass_l: [mk_a(556), mk_a(441)],
            allpass_r: [mk_a(579), mk_a(464)],
        }
    }

    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32], wet: f32, dry: f32) {
        let wet = wet.clamp(0.0, 1.0);
        let dry = dry.clamp(0.0, 1.5);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let in_m = (*l + *r) * 0.25;
            let mut acc_l = 0.0;
            let mut acc_r = 0.0;
            for c in &mut self.combs_l {
                acc_l += c.process(in_m);
            }
            for c in &mut self.combs_r {
                acc_r += c.process(in_m);
            }
            for a in &mut self.allpass_l {
                acc_l = a.process(acc_l);
            }
            for a in &mut self.allpass_r {
                acc_r = a.process(acc_r);
            }
            *l = *l * dry + acc_l * wet;
            *r = *r * dry + acc_r * wet;
        }
    }
}

/// Fast stereo envelope peak limiter preventing bus saturation/clipping.
#[derive(Clone, Debug)]
pub struct PeakLimiter {
    pub threshold: f32,
    envelope: f32,
}

impl PeakLimiter {
    pub fn new(threshold: f32) -> Self {
        Self {
            threshold: threshold.clamp(0.2, 0.99),
            envelope: 0.0,
        }
    }

    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let peak = l.abs().max(r.abs());
            if peak > self.envelope {
                self.envelope = peak;
            } else {
                self.envelope = self.envelope * 0.995 + peak * 0.005;
            }
            if self.envelope > self.threshold {
                let g = self.threshold / self.envelope;
                *l *= g;
                *r *= g;
            }
        }
    }
}

/// Hierarchical DSP mixer bus graph (`Master <- [Bgm, Sfx, Ambience, Voice]`).
pub struct AudioBusGraph {
    pub sample_rate: f32,
    pub max_polyphony: usize,
    pub active_voices: usize,
    pub master_limiter: PeakLimiter,
    bus_gains: BTreeMap<AudioBus, f32>,
    bus_presets: BTreeMap<AudioBus, BusEffectPreset>,
    reverb: FreeverbReverb,
    underwater_lpf: BiquadFilter,
}

impl AudioBusGraph {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8000) as f32;
        let mut bus_gains = BTreeMap::new();
        let mut bus_presets = BTreeMap::new();
        for b in [AudioBus::Master, AudioBus::Bgm, AudioBus::Sfx, AudioBus::Ambience, AudioBus::Voice] {
            bus_gains.insert(b, 1.0);
            bus_presets.insert(b, BusEffectPreset::Dry);
        }
        Self {
            sample_rate: sr,
            max_polyphony: 24,
            active_voices: 0,
            master_limiter: PeakLimiter::new(0.95),
            bus_gains,
            bus_presets,
            reverb: FreeverbReverb::new(sr, 0.78, 0.25),
            underwater_lpf: BiquadFilter::new_lowpass(sr, 650.0, 0.8),
        }
    }

    pub fn set_bus_gain(&mut self, bus: AudioBus, gain: f32) {
        self.bus_gains.insert(bus, gain.clamp(0.0, 2.0));
    }

    pub fn set_bus_effect(&mut self, bus: AudioBus, preset: BusEffectPreset) {
        self.bus_presets.insert(bus, preset);
    }

    pub fn try_allocate_voice(&mut self) -> bool {
        if self.active_voices >= self.max_polyphony.max(1) {
            return false;
        }
        self.active_voices += 1;
        true
    }

    pub fn release_voice(&mut self) {
        self.active_voices = self.active_voices.saturating_sub(1);
    }

    pub fn process_bus_block(&mut self, bus: AudioBus, left: &mut [f32], right: &mut [f32]) {
        let g = self.bus_gains.get(&bus).copied().unwrap_or(1.0)
            * self.bus_gains.get(&AudioBus::Master).copied().unwrap_or(1.0);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            *l *= g;
            *r *= g;
        }
        match self.bus_presets.get(&bus).copied().unwrap_or(BusEffectPreset::Dry) {
            BusEffectPreset::Dry => {}
            BusEffectPreset::CaveReverb => self.reverb.process_stereo(left, right, 0.45, 0.82),
            BusEffectPreset::UnderwaterLowpass => self.underwater_lpf.process_stereo(left, right),
        }
        self.master_limiter.process_stereo(left, right);
    }
}

pub fn rms_energy(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

pub fn measure_lpf_attenuation_db(sample_rate: u32, cutoff_hz: f32, probe_hz: f32) -> f32 {
    let n = 2048usize;
    let mut l: Vec<f32> = (0..n)
        .map(|i| (i as f32 * probe_hz * 2.0 * PI / sample_rate as f32).sin() * 0.5)
        .collect();
    let mut r = l.clone();
    let in_rms = rms_energy(&l).max(1e-6);
    let mut lpf = BiquadFilter::new_lowpass(sample_rate as f32, cutoff_hz, 0.707);
    lpf.process_stereo(&mut l, &mut r);
    let out_rms = rms_energy(&l[n / 2..]).max(1e-7);
    20.0 * (out_rms / in_rms).log10()
}

pub fn measure_reverb_tail_rms(sample_rate: u32) -> f32 {
    let impulse_len = 512usize;
    let tail_len = 2048usize;
    let mut l = vec![0.0f32; impulse_len + tail_len];
    let mut r = vec![0.0f32; impulse_len + tail_len];
    for i in 0..64 {
        l[i] = 0.8;
        r[i] = 0.8;
    }
    let mut rev = FreeverbReverb::new(sample_rate as f32, 0.82, 0.2);
    rev.process_stereo(&mut l, &mut r, 0.6, 0.8);
    rms_energy(&l[impulse_len..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biquad_lowpass_attenuates_high_freq_and_freeverb_creates_tail() {
        let pass_db = measure_lpf_attenuation_db(44100, 700.0, 120.0);
        let stop_db = measure_lpf_attenuation_db(44100, 700.0, 5500.0);
        assert!(pass_db > -1.5, "expected 120Hz passband intact: {pass_db} dB");
        assert!(stop_db < -20.0, "expected 5.5kHz strongly attenuated: {stop_db} dB");

        let tail = measure_reverb_tail_rms(44100);
        assert!(tail > 0.015, "expected non-zero Freeverb tail RMS, got {tail}");
    }

    #[test]
    fn audio_bus_graph_routing_limiter_and_max_polyphony() {
        let mut graph = AudioBusGraph::new(44100);
        graph.max_polyphony = 2;
        assert!(graph.try_allocate_voice());
        assert!(graph.try_allocate_voice());
        assert!(!graph.try_allocate_voice(), "polyphony cap should block 3rd voice");
        graph.release_voice();
        assert!(graph.try_allocate_voice());

        graph.set_bus_gain(AudioBus::Sfx, 1.8);
        graph.set_bus_effect(AudioBus::Sfx, BusEffectPreset::UnderwaterLowpass);
        let mut l = vec![0.95f32; 512];
        let mut r = vec![0.95f32; 512];
        graph.process_bus_block(AudioBus::Sfx, &mut l, &mut r);
        assert!(l.iter().all(|s| s.abs() <= 0.99), "peak limiter must prevent clipping");
    }
}
