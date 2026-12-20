//! Offline, bounded speech feature extraction. The result contains only
//! coarse mouth shapes and timing. No speech recognition or audio output.
use super::{Cue, Track, Viseme};
use std::f32::consts::PI;

const MAX_BYTES: usize = 128 * 1024 * 1024;
const HZ: usize = 50;

struct Wave<'a> {
    data: &'a [u8],
    format: u16,
    rate: usize,
    channels: usize,
    bytes: usize,
}

fn u16le(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}
fn u32le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

impl<'a> Wave<'a> {
    fn read(src: &'a [u8]) -> Result<Self, String> {
        if !(44..=MAX_BYTES).contains(&src.len())
            || &src[..4] != b"RIFF"
            || &src[8..12] != b"WAVE"
            || u32le(&src[4..]) as usize != src.len() - 8
        {
            return Err("expected one RIFF/WAVE stream up to 128 MiB".into());
        }
        let mut fmt = None;
        let mut data = None;
        let mut remaining = &src[12..];
        let mut chunks = 0;
        while !remaining.is_empty() {
            chunks += 1;
            if chunks > 4096 || remaining.len() < 8 {
                return Err("invalid WAV chunk table".into());
            }
            let length = u32le(&remaining[4..]) as usize;
            let body = &remaining[8..];
            if length > body.len() || length + length % 2 > body.len() {
                return Err("WAV chunk exceeds file size".into());
            }
            let chunk = &body[..length];
            match &remaining[..4] {
                b"fmt " => {
                    if fmt.replace(chunk).is_some() {
                        return Err("duplicate WAV format".into());
                    }
                }
                b"data" => {
                    if data.replace(chunk).is_some() {
                        return Err("duplicate WAV data".into());
                    }
                }
                _ => {}
            }
            remaining = &body[length + length % 2..];
        }
        let header = fmt.ok_or("missing WAV format")?;
        let bytes = data.ok_or("missing WAV data")?;
        if header.len() < 16 {
            return Err("short WAV format".into());
        }
        let mut format = u16le(header);
        let channels = u16le(&header[2..]) as usize;
        let rate = u32le(&header[4..]) as usize;
        let bits = u16le(&header[14..]);
        if format == 0xfffe {
            // WAVE_FORMAT_EXTENSIBLE with an uncompressed PCM or float GUID.
            if header.len() < 40
                || u16le(&header[16..]) < 22
                || u16le(&header[16..]) as usize > header.len() - 18
                || u16le(&header[18..]) != bits
                || header[26..40] != [0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]
            {
                return Err("unsupported WAVE_FORMAT_EXTENSIBLE subtype".into());
            }
            format = u16le(&header[24..]);
        }
        if !matches!((format, bits), (1, 16 | 24 | 32) | (3, 32))
            || !(1..=2).contains(&channels)
            || !(8_000..=96_000).contains(&rate)
        {
            return Err(
                "speech input requires mono/stereo WAV, PCM16/24/32 or float32 at 8..96 kHz".into(),
            );
        }
        let size = bits as usize / 8;
        let stride = size * channels;
        if u16le(&header[12..]) as usize != stride
            || u32le(&header[8..]) as usize != rate * stride
            || bytes.is_empty()
            || bytes.len() % stride != 0
            || bytes.len() / stride > rate * 600
        {
            return Err("inconsistent WAV frame layout or duration outside (0,600] seconds".into());
        }
        Ok(Self {
            data: bytes,
            format,
            rate,
            channels,
            bytes: size,
        })
    }
    fn decode(&self, b: &[u8]) -> Result<f32, String> {
        let sample = match (self.format, self.bytes) {
            (1, 2) => (u16le(b) as i16) as f32 / 32768.,
            (1, 3) => i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / 2147483648.,
            (1, 4) => (u32le(b) as i32) as f32 / 2147483648.,
            (3, 4) => f32::from_bits(u32le(b)),
            _ => unreachable!(),
        };
        if !sample.is_finite() {
            return Err("non-finite WAV sample".into());
        }
        Ok(sample.clamp(-1., 1.))
    }
    fn features(&self, from: usize, to: usize, poles: &[f32; 4]) -> Result<Features, String> {
        // Use the stronger channel to avoid cancelling opposite-polarity
        // stereo microphones. Filter each independently, without playback.
        let stride = self.bytes * self.channels;
        let frames = &self.data[from * stride..to * stride];
        let mut strongest = Features::default();
        for channel in 0..self.channels {
            let offset = channel * self.bytes;
            let mut state = [self.decode(&frames[offset..])?; 4];
            let mut power = [0.; 4];
            let mut energy = 0.;
            let mut changes = 0;
            let mut prev = 0.;
            for frame in frames.chunks_exact(stride) {
                let value = self.decode(&frame[offset..])?;
                let mut bands = [0.; 4];
                for i in 0..4 {
                    let step = (value - state[i]) * poles[i];
                    bands[i] = state[i] + step;
                    state[i] += step * 2.;
                }
                let signal = value - bands[0];
                energy += signal * signal;
                if signal * prev < 0. {
                    changes += 1;
                }
                prev = signal;
                let split = [
                    bands[1] - bands[0],
                    bands[2] - bands[1],
                    bands[3] - bands[2],
                    value - bands[3],
                ];
                for (p, x) in power.iter_mut().zip(split) {
                    *p += x * x;
                }
            }
            let n = (to - from) as f32;
            let rms = (energy / n).sqrt();
            if rms > strongest.rms {
                let sum = power.iter().sum::<f32>().max(1e-15);
                strongest = Features {
                    rms,
                    crossings: changes as f32 * self.rate as f32 / n,
                    bands: power.map(|p| p / sum),
                };
            }
        }
        Ok(strongest)
    }
}

#[derive(Clone, Copy, Default, Debug)]
struct Features {
    rms: f32,
    crossings: f32,
    bands: [f32; 4],
}
impl Features {
    fn cue(self, time: f32, reference: f32) -> Cue {
        let gate = (reference * 0.025).max(0.0015);
        if self.rms <= gate {
            return Cue {
                time,
                ..Default::default()
            };
        }
        let level = (self.rms / reference).min(1.);
        let [low, mid, front, hiss] = self.bands;
        let viseme = if self.crossings > 6100. || hiss > 0.66 {
            Viseme::Ss
        } else if self.crossings > 4100. || hiss > 0.42 {
            if level > 0.52 {
                Viseme::Ch
            } else {
                Viseme::Ff
            }
        } else if front > 0.41 || self.crossings > 2100. {
            if level < 0.57 {
                Viseme::Ih
            } else {
                Viseme::E
            }
        } else if low > 0.67 {
            if level < 0.53 {
                Viseme::Ou
            } else {
                Viseme::Oh
            }
        } else if mid > 0.27 && level > 0.56 {
            Viseme::Aa
        } else if low > 0.41 {
            Viseme::Rr
        } else {
            Viseme::Kk
        };
        // Quantization allows adjacent stable plateaus to share just two
        // keys. Silent windows always remain closed with no fabricated cue.
        let strength = ((0.25 + 0.75 * level.sqrt()) * 20.).round() / 20.;
        Cue {
            time,
            viseme,
            strength,
        }
    }
}

impl Track {
    /// Estimate visible articulation in a supplied speech recording at 50 Hz.
    /// This is an acoustic heuristic. It cannot recover words, phonemes or
    /// reliable linguistic timing. Author critical consonants with explicit cues.
    pub fn from_wav(bytes: &[u8]) -> Result<Self, String> {
        let wave = Wave::read(bytes)?;
        let samples = wave.data.len() / (wave.channels * wave.bytes);
        let duration = samples as f32 / wave.rate as f32;
        let count = ((samples as u64) * HZ as u64).div_ceil(wave.rate as u64) as usize;
        // Four bilinear one-pole filters bound the energy below 80 Hz,
        // 80..420, 420..1120, 1120..2500 Hz and the remaining high band.
        let poles = [80., 420., 1120., 2500.].map(|f| {
            let k = (PI * f / wave.rate as f32).tan();
            k / (1. + k)
        });
        let mut features = Vec::with_capacity(count);
        let frame = |i: usize| (i * wave.rate / HZ).min(samples);
        for i in 0..count {
            features.push(wave.features(frame(i), frame(i + 1), &poles)?);
        }
        let mut rms: Vec<_> = features.iter().map(|f| f.rms).collect();
        rms.sort_unstable_by(f32::total_cmp);
        let reference = rms[count * 9 / 10].max(0.13 * rms[count - 1]).max(0.002);
        let mut keys: Vec<Cue> = Vec::with_capacity(count + 1);
        for (i, f) in features.iter().enumerate() {
            let t = i as f32 / HZ as f32;
            if t >= duration {
                break;
            }
            let mut cue = f.cue(t, reference);
            if i > 0 && i + 1 < count && cue.viseme != Viseme::Sil {
                let before = features[i - 1].cue(t, reference).viseme;
                let after = features[i + 1].cue(t, reference).viseme;
                if before == after && before != Viseme::Sil {
                    cue.viseme = before;
                }
            }
            let same = |v: &Cue| v.viseme == cue.viseme && v.strength == cue.strength;
            if keys.len() >= 2 && keys[keys.len() - 2..].iter().all(same) {
                *keys.last_mut().unwrap() = cue;
            } else {
                keys.push(cue);
            }
        }
        keys.push(Cue {
            time: duration,
            ..Default::default()
        });
        let track = Self { duration, keys };
        track.validate()?;
        Ok(track)
    }
}
