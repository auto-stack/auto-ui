//! FACS-inspired control layer for the portrait. Direct blend shapes are
//! supplemented by expressions composed from existing portrait channels.
//! Cue tracks can be authored by hand or estimated from local speech.
use super::expression::{ExpressionPose, FacialPose};
use serde::{Deserialize, Serialize};
mod curve;
mod sculpt;
#[cfg(test)]
mod tests;
mod wav;
pub use curve::{Cue, Speech, Timeline, Track, Viseme};
pub(super) use sculpt::deform;

pub const CHANNELS: [&str; 12] = [
    "brow_inner_left",
    "brow_inner_right",
    "brow_outer_left",
    "brow_outer_right",
    "smile_left",
    "smile_right",
    "lip_stretch",
    "lip_press",
    "lip_funnel",
    "lip_lower_down",
    "tongue_up",
    "lip_bite",
];

fn one() -> f32 {
    1.
}
fn zero(value: &f32) -> bool {
    *value == 0.
}
fn valid(value: f32) -> bool {
    (0.0..=1.).contains(&value)
}

// Each field uses the same serialized name and validation rule. Omit
// unassigned channels so compact exports scale with the author's intent.
macro_rules! controls {
    ($name:ident { $($field:ident),+ $(,)? }) => {
        #[derive(Clone,Copy,Debug,Default,PartialEq,Serialize,Deserialize)]
        #[serde(default,deny_unknown_fields)]
        pub struct $name {
            $(#[serde(skip_serializing_if="zero")] pub $field:f32,)+
        }
        impl $name {
            pub fn validate(&self)->Result<(),String>{
                $(if !valid(self.$field){return Err(concat!(stringify!($name),".",stringify!($field)," must be in 0..1").into());})+
                Ok(())
            }
        }
    }
}

controls!(Units {
    au1,
    au1_left,
    au1_right,
    au2,
    au2_left,
    au2_right,
    au4,
    au6,
    au7,
    au9,
    au10,
    au12,
    au12_left,
    au12_right,
    au15,
    au16,
    au18,
    au20,
    au22,
    au23,
    au24,
    au25,
    au26,
    au27,
    au28,
    au43,
    au45,
    au46_left,
    au46_right
});
controls!(Emotion {
    joy,
    sadness,
    anger,
    surprise,
    fear,
    disgust
});

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Action {
    pub au: Units,
    pub emotion: Emotion,
    pub visemes: Timeline,
    pub looping: bool,
    pub gain: f32,
}
impl Default for Action {
    fn default() -> Self {
        Self {
            au: Units::default(),
            emotion: Emotion::default(),
            visemes: Timeline::default(),
            looping: false,
            gain: 1.,
        }
    }
}

fn merge(a: f32, b: f32) -> f32 {
    a + (1. - a) * b.clamp(0., 1.)
}
impl Units {
    fn with_emotion(mut self, e: Emotion) -> Self {
        // Relative intensity blends competing emotion presets. A weak
        // expression remains weak when its total contribution is below one.
        let scale = 1. / (e.joy + e.sadness + e.anger + e.surprise + e.fear + e.disgust).max(1.);
        let [joy, sad, anger, surprise, fear, disgust] =
            [e.joy, e.sadness, e.anger, e.surprise, e.fear, e.disgust].map(|w| w * scale);
        self.au1 = merge(self.au1, 0.88 * sad + surprise + 0.77 * fear);
        self.au2 = merge(self.au2, 0.85 * surprise + 0.76 * fear);
        self.au4 = merge(
            self.au4,
            0.42 * sad + 0.96 * anger + 0.41 * fear + 0.61 * disgust,
        );
        self.au6 = merge(self.au6, 0.67 * joy);
        self.au7 = merge(self.au7, 0.83 * anger + 0.33 * disgust);
        self.au9 = merge(self.au9, 0.95 * disgust);
        self.au10 = merge(self.au10, 0.42 * disgust);
        self.au12 = merge(self.au12, joy);
        self.au15 = merge(self.au15, 0.86 * sad + 0.25 * anger + 0.30 * disgust);
        self.au16 = merge(self.au16, 0.32 * disgust);
        self.au20 = merge(self.au20, 0.78 * fear);
        self.au24 = merge(self.au24, 0.89 * anger);
        self.au25 = merge(self.au25, 0.38 * joy + 0.51 * fear);
        self.au26 = merge(self.au26, 0.72 * surprise + 0.19 * fear);
        self
    }

    fn channels(self) -> [f32; 24] {
        let a = self;
        // AU6 uses lid tightening plus a small cheek volume change. AU9/10
        // share the existing nasal and upper-lip sculpt. AU23/28 approximate
        // tightening and lip suck using lip pressure and the lower-lip roll.
        [
            merge(a.au43, a.au45),
            a.au12,
            0.,
            0.24 * a.au25 + 0.85 * a.au26 + a.au27,
            a.au18,
            a.au15,
            merge(a.au7, 0.62 * a.au6),
            merge(0.81 * a.au9, a.au10) + a.au25 * 0.17,
            0.33 * a.au6,
            a.au46_left,
            a.au46_right,
            merge(a.au4, 0.18 * a.au9),
            merge(a.au1, a.au1_left),
            merge(a.au1, a.au1_right),
            merge(a.au2, a.au2_left),
            merge(a.au2, a.au2_right),
            a.au12_left,
            a.au12_right,
            merge(a.au20, 0.48 * a.au27),
            merge(a.au24, 0.73 * a.au23) + 0.14 * a.au28,
            a.au22,
            a.au16,
            0.,
            a.au28,
        ]
    }
}

impl Action {
    pub fn validate(self) -> Result<(), String> {
        self.au.validate()?;
        self.emotion.validate()?;
        if !valid(self.gain) {
            return Err("action.gain must be in 0..1".into());
        }
        self.visemes.validate()?;
        if self.looping && self.keys().last().is_none_or(|k| k.time <= 0.) {
            return Err("looping visemes require a positive end time".into());
        }
        Ok(())
    }
    pub fn keys(&self) -> &[Cue] {
        self.visemes.as_slice()
    }
    pub fn sample(&self, time: f32) -> [f32; 24] {
        self.weights(time, ExpressionPose::default(), FacialPose::default(), None)
    }

    /// Primary and facial controls are uncorrected P3 inputs. The output
    /// order matches expression::channels, prior to limb correctives.
    pub fn weights(
        &self,
        time: f32,
        primary: ExpressionPose,
        facial: FacialPose,
        speech: Option<Speech>,
    ) -> [f32; 24] {
        let mut out = [0.; 24];
        out[..3].copy_from_slice(&primary.weights());
        out[3..12].copy_from_slice(&facial.weights());
        for (dst, v) in out
            .iter_mut()
            .zip(self.au.with_emotion(self.emotion).channels())
        {
            *dst = merge(*dst, self.gain * v.clamp(0., 1.));
        }
        let speech = speech.unwrap_or_else(|| self.visemes.sample(time, self.looping));
        speech.apply(&mut out, self.gain);
        // Opposing controls share a finite travel budget. A full blink closes
        // each lid once, regardless of simultaneous unilateral requests.
        out[9] *= 1. - out[0];
        out[10] *= 1. - out[0];
        out[6] *= (1. - out[0] - out[9].max(out[10])).max(0.);
        out[1] *= 1. - out[5];
        out[2] *= 1. - out[11];
        for v in [12, 13, 14, 15] {
            out[v] *= (1. - out[2]) * (1. - 0.74 * out[11]);
        }
        out[16] *= (1. - out[1]) * (1. - out[5]);
        out[17] *= (1. - out[1]) * (1. - out[5]);
        let close = 1. - out[19];
        for i in [3, 7, 20, 21] {
            out[i] *= close;
        }
        out[18] *= 1. - out[4].max(out[20]);
        out[21] *= (1. - out[23]) * (1. - 0.62 * out[3]);
        out[20] *= 1. - 0.62 * out[4];
        out[22] *= (1. - out[23]) * close;
        out.map(|v| v.clamp(0., 1.))
    }
}
