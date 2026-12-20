//! The embedded authoring timeline is deliberately small and Copy. Runtime
//! speech clips are independent, reusable tracks with the same cue format.
use super::{one, valid};
use serde::{
    de::{Error, SeqAccess, Visitor},
    Deserialize, Deserializer, Serialize, Serializer,
};
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum Viseme {
    #[default]
    Sil,
    Pp,
    Ff,
    Th,
    Dd,
    Kk,
    Ch,
    Ss,
    Nn,
    Rr,
    Aa,
    E,
    Ih,
    Oh,
    Ou,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    /// Seconds from the beginning of the clip.
    pub time: f32,
    pub viseme: Viseme,
    #[serde(default = "one")]
    pub strength: f32,
}
impl Default for Cue {
    fn default() -> Self {
        Self {
            time: 0.,
            viseme: Viseme::Sil,
            strength: 1.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Speech {
    /// Viseme order is Sil, Pp, Ff, Th, Dd, Kk, Ch, Ss, Nn, Rr,
    /// Aa, E, Ih, Oh, Ou. Sil leaves authored facial motion untouched.
    pub weights: [f32; 15],
}
impl Speech {
    pub fn validate(self) -> Result<(), String> {
        if self.weights.iter().any(|&v| !valid(v)) || self.weights.iter().sum::<f32>() > 1.00001 {
            return Err("speech weights must be in 0..1 and sum to at most one".into());
        }
        Ok(())
    }
    pub fn single(viseme: Viseme, strength: f32) -> Self {
        let mut s = Self::default();
        if viseme != Viseme::Sil {
            s.weights[viseme as usize] = strength;
        }
        s
    }
    pub(super) fn apply(self, out: &mut [f32; 24], gain: f32) {
        // Jaw, pucker, upper-lip lift, stretch, press, funnel, lower lip,
        // tongue elevation and lower-lip roll. Each row sums with the next
        // during coarticulation, without displacing the teeth independently.
        const MOUTH: [usize; 9] = [3, 4, 7, 18, 19, 20, 21, 22, 23];
        const POSES: [[f32; 9]; 15] = [
            [0.; 9],                                         // silence
            [0., 0.04, 0., 0., 1., 0., 0., 0., 0.],          // p b m
            [0.06, 0., 0.25, 0.21, 0., 0., 0., 0., 0.98],    // f v
            [0.27, 0., 0.18, 0.16, 0., 0., 0.31, 1., 0.],    // th
            [0.22, 0., 0.12, 0.27, 0., 0., 0.08, 0.8, 0.],   // d t
            [0.35, 0., 0.04, 0.05, 0., 0., 0.12, 0.36, 0.],  // k g
            [0.15, 0.36, 0.17, 0., 0., 0.56, 0.05, 0., 0.],  // ch sh
            [0.075, 0., 0.18, 0.44, 0., 0., 0.19, 0.29, 0.], // s z
            [0.12, 0., 0.06, 0.17, 0., 0., 0.04, 0.71, 0.],  // n l
            [0.20, 0.41, 0., 0., 0., 0.26, 0., 0.55, 0.],    // r
            [0.95, 0., 0.10, 0.18, 0., 0., 0.32, 0., 0.],    // open a
            [0.38, 0., 0.19, 0.92, 0., 0., 0.2, 0., 0.],     // e
            [0.19, 0., 0.13, 0.74, 0., 0., 0.11, 0.21, 0.],  // i
            [0.54, 0.38, 0., 0., 0., 0.86, 0., 0., 0.],      // o
            [0.16, 0.97, 0., 0., 0., 0.73, 0., 0., 0.],      // u
        ];
        let active = self.weights[1..].iter().sum::<f32>();
        if active <= 0. || gain <= 0. {
            return;
        }
        let mix = active.min(1.) * gain;
        for (j, channel) in MOUTH.into_iter().enumerate() {
            let value = self
                .weights
                .iter()
                .zip(POSES.iter())
                .map(|(w, p)| w * p[j])
                .sum::<f32>()
                / active;
            out[channel] += (value - out[channel]) * mix;
        }
        let rounded = out[20].max(out[4]).max(out[19]);
        for i in [1, 5, 16, 17] {
            out[i] *= 1. - 0.77 * rounded * mix;
        }
    }
}

const MAX_INLINE: usize = 32;
pub(super) const MAX_KEYS: usize = 30002;
pub(super) const MAX_SECONDS: f32 = 600.;
fn validate(keys: &[Cue], end: f32) -> Result<(), String> {
    let mut prev = -1.;
    for key in keys {
        if !valid(key.strength) || !(0.0..=end).contains(&key.time) || key.time <= prev {
            return Err(
                "visemes require strictly increasing times inside the clip and strengths in 0..1"
                    .into(),
            );
        }
        prev = key.time;
    }
    Ok(())
}

fn sample(keys: &[Cue], time: f32) -> Speech {
    let index = keys.partition_point(|k| k.time <= time);
    if index == 0 {
        return Speech::default();
    }
    let a = keys[index - 1];
    let mut result = Speech::single(a.viseme, a.strength);
    if let Some(b) = keys.get(index) {
        let width = (b.time - a.time).min(0.085);
        let x = ((time - b.time + width) / width).clamp(0., 1.);
        let blend = x * x * (3. - 2. * x);
        result.weights[a.viseme as usize] *= 1. - blend;
        if b.viseme != Viseme::Sil {
            result.weights[b.viseme as usize] += blend * b.strength;
        }
    }
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Timeline {
    keys: [Cue; MAX_INLINE],
    len: usize,
}
impl Timeline {
    pub fn new(keys: &[Cue]) -> Result<Self, String> {
        if keys.len() > MAX_INLINE {
            return Err("inline timeline supports up to 32 cues".into());
        }
        let mut timeline = Self {
            len: keys.len(),
            ..Default::default()
        };
        timeline.keys[..keys.len()].copy_from_slice(keys);
        timeline.validate()?;
        Ok(timeline)
    }
    pub fn as_slice(&self) -> &[Cue] {
        &self.keys[..self.len]
    }
    pub fn validate(&self) -> Result<(), String> {
        validate(self.as_slice(), MAX_SECONDS)
    }
    pub fn sample(&self, time: f32, looping: bool) -> Speech {
        let Some(end) = self.as_slice().last().map(|k| k.time) else {
            return Speech::default();
        };
        if !time.is_finite() || time < 0. {
            return Speech::default();
        }
        let t = if looping && end > 0. {
            time.rem_euclid(end)
        } else {
            time
        };
        if t > end {
            return Speech::default();
        }
        sample(self.as_slice(), t)
    }
}

impl Serialize for Timeline {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.as_slice().serialize(s)
    }
}
impl<'de> Deserialize<'de> for Timeline {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let keys = read_keys::<_, MAX_INLINE>(d)?;
        Self::new(&keys).map_err(D::Error::custom)
    }
}

fn read_keys<'de, D: Deserializer<'de>, const N: usize>(d: D) -> Result<Vec<Cue>, D::Error> {
    struct Limited<const N: usize>;
    impl<'de, const N: usize> Visitor<'de> for Limited<N> {
        type Value = Vec<Cue>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "up to {N} viseme cues")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<Cue>, A::Error> {
            let mut keys = Vec::new();
            while let Some(key) = seq.next_element()? {
                if keys.len() >= N {
                    return Err(A::Error::invalid_length(keys.len() + 1, &self));
                }
                keys.push(key);
            }
            Ok(keys)
        }
    }
    d.deserialize_seq(Limited::<N>)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Track {
    pub duration: f32,
    pub keys: Vec<Cue>,
}
impl Track {
    pub fn validate(&self) -> Result<(), String> {
        if !(0. < self.duration && self.duration <= MAX_SECONDS)
            || self.keys.is_empty()
            || self.keys.len() > MAX_KEYS
        {
            return Err(
                "speech track requires a duration in (0,600] seconds and 1..30002 keys".into(),
            );
        }
        validate(&self.keys, self.duration)
    }
    pub fn sample(&self, time: f32) -> Speech {
        if !(0.0..=self.duration).contains(&time) {
            return Speech::default();
        }
        sample(&self.keys, time)
    }
}

impl<'de> Deserialize<'de> for Track {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        fn read<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Cue>, D::Error> {
            read_keys::<_, MAX_KEYS>(d)
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            duration: f32,
            #[serde(deserialize_with = "read")]
            keys: Vec<Cue>,
        }
        let Raw { duration, keys } = Raw::deserialize(d)?;
        let track = Self { duration, keys };
        track.validate().map_err(D::Error::custom)?;
        Ok(track)
    }
}
