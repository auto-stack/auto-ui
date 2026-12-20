//! Facial deltas in bind space. AGE applies them before the joint palette.
use super::{head, motion, Face, Mesh, Profile};
use crate::assets::glb::MorphTarget;
use serde::{Deserialize, Serialize};

pub const CHANNELS: [&str; 3] = ["blink", "smile", "brow"];
pub const FACIAL_CHANNELS: [&str; 9] = [
    "jaw_open",
    "pucker",
    "frown",
    "squint",
    "sneer",
    "cheek_puff",
    "blink_left",
    "blink_right",
    "brow_down",
];

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct FacialPose {
    pub jaw_open: f32,
    pub pucker: f32,
    pub frown: f32,
    pub squint: f32,
    pub sneer: f32,
    pub cheek_puff: f32,
    pub blink_left: f32,
    pub blink_right: f32,
    pub brow_down: f32,
}
impl FacialPose {
    pub fn weights(self) -> [f32; 9] {
        [
            self.jaw_open,
            self.pucker,
            self.frown,
            self.squint,
            self.sneer,
            self.cheek_puff,
            self.blink_left,
            self.blink_right,
            self.brow_down,
        ]
    }
    pub fn from_weights(
        [jaw_open,pucker,frown,squint,sneer,cheek_puff,blink_left,blink_right,brow_down]:[f32;9],
    ) -> Self {
        Self {
            jaw_open,
            pucker,
            frown,
            squint,
            sneer,
            cheek_puff,
            blink_left,
            blink_right,
            brow_down,
        }
    }
    pub fn validate(self) -> Result<(), String> {
        if self.weights().iter().all(|v| (0.0..=1.).contains(v)) {
            Ok(())
        } else {
            Err("facial pose weights must be in 0..1".into())
        }
    }
}

/// Rest and peak are independent of the automatic blink/smile clock.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Performance {
    pub rest: FacialPose,
    pub peak: FacialPose,
    pub period: f32,
    pub phase: f32,
}
impl Default for Performance {
    fn default() -> Self {
        Self {
            rest: FacialPose::default(),
            peak: FacialPose::default(),
            period: 2.,
            phase: 0.,
        }
    }
}
impl Performance {
    pub fn validate(self) -> Result<(), String> {
        self.rest.validate()?;
        self.peak.validate()?;
        if !(0.5..=30.).contains(&self.period) || !(0.0..=1.).contains(&self.phase) {
            return Err("invalid performance timing".into());
        }
        Ok(())
    }
    pub fn sample(self, time: f32) -> FacialPose {
        let t = ((time.rem_euclid(self.period) / self.period + self.phase) * std::f32::consts::PI)
            .sin()
            .powi(2);
        let a = self.rest.weights();
        let b = self.peak.weights();
        FacialPose::from_weights(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
    }
}
pub fn channels(p: Profile) -> Vec<&'static str> {
    let mut names = Vec::new();
    if p.expressions.is_some() || p.portrait.is_some() || p.native_face {
        names.extend(CHANNELS);
    }
    if p.portrait.is_some() || p.native_face {
        names.extend(FACIAL_CHANNELS);
        if p.action.is_some() {
            names.extend(super::action::CHANNELS);
        }
    }
    if p.anatomy.is_some() {
        names.extend(super::anatomy::CHANNELS);
    }
    names
}
/// Keep one evaluator for direct AGE playback and baked glTF weight tracks.
pub(crate) fn weights(
    p: Profile,
    rig: &super::Rig,
    pose: &[glam::Mat4],
    time: f32,
    primary: Option<ExpressionPose>,
    facial: Option<FacialPose>,
    speech: Option<super::action::Speech>,
) -> Result<Vec<f32>, String> {
    let mut out = Vec::new();
    if p.expressions.is_some() || p.portrait.is_some() || p.native_face {
        let mut first = primary
            .or_else(|| p.expressions.map(|s| s.sample(time)))
            .unwrap_or_default();
        if p.portrait.is_some() || p.native_face {
            let mut extra = facial
                .or_else(|| p.performance.map(|s| s.sample(time)))
                .unwrap_or_default();
            if let Some(action) = &p.action {
                if let Some(s) = speech {
                    s.validate()?;
                }
                out.extend(action.weights(time, first, extra, speech));
            } else {
                // A global blink and a wink cannot both close the same lid twice.
                extra.blink_left *= 1. - first.blink;
                extra.blink_right *= 1. - first.blink;
                extra.squint *=
                    (1. - first.blink - extra.blink_left.max(extra.blink_right)).max(0.);
                first.smile *= 1. - extra.frown;
                first.brow *= 1. - extra.brow_down;
                out.extend(first.weights());
                out.extend(extra.weights());
            }
        } else {
            out.extend(first.weights());
        }
    }
    if let Some(a) = p.anatomy {
        out.extend(super::anatomy::weights(rig, pose, a)?);
    }
    Ok(out)
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ExpressionPose {
    pub blink: f32,
    pub smile: f32,
    pub brow: f32,
}
impl ExpressionPose {
    pub fn weights(self) -> [f32; 3] {
        [self.blink, self.smile, self.brow]
    }
    pub fn validate(self) -> Result<(), String> {
        if self.weights().iter().all(|v| (0.0..=1.0).contains(v)) {
            Ok(())
        } else {
            Err("expression weights must be in 0..1".into())
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Expressions {
    pub blink_period: f32,
    pub blink_duration: f32,
    pub smile: f32,
    pub brow: f32,
    pub period: f32,
    pub phase: f32,
}
impl Default for Expressions {
    fn default() -> Self {
        Self {
            blink_period: 3.,
            blink_duration: 0.18,
            smile: 0.8,
            brow: 0.65,
            period: 4.,
            phase: 0.,
        }
    }
}
impl Expressions {
    pub fn validate(self) -> Result<(), String> {
        if !(0.5..=30.).contains(&self.blink_period)
            || !(0.06..=0.45).contains(&self.blink_duration)
            || !(0.5..=30.).contains(&self.period)
            || ![self.phase, self.smile, self.brow]
                .iter()
                .all(|v| (0.0..=1.).contains(v))
        {
            return Err("invalid expressions timing or amplitude".into());
        }
        Ok(())
    }
    pub fn sample(self, time: f32) -> ExpressionPose {
        let phase = |period: f32| (time.rem_euclid(period) / period + self.phase).fract();
        let d =
            (phase(self.blink_period) - 0.5).abs() * 2. * self.blink_period / self.blink_duration;
        let t = phase(self.period) * std::f32::consts::PI;
        ExpressionPose {
            blink: 1. - super::smooth(0., 1., d),
            smile: self.smile * t.sin().powi(2),
            brow: self.brow * (2. * t).sin().powi(2),
        }
    }
}

pub(super) fn targets(mesh: &Mesh, profile: Profile) -> Result<Vec<MorphTarget>, String> {
    let first = mesh
        .regions
        .iter()
        .find(|r| r.name == "face_skin")
        .ok_or("missing face")?
        .first;
    let last = mesh
        .regions
        .iter()
        .find(|r| r.name == "right_eye")
        .ok_or("missing eyes")?;
    let count = last.first + last.count - first;
    let base = profile.face;
    let mut targets = Vec::new();
    let count_targets = if profile.action.is_some() {
        12 + super::action::CHANNELS.len()
    } else if profile.portrait.is_some() {
        12
    } else {
        3
    };
    for channel in 0..count_targets {
        let face = match channel {
            0 => Face { blink: 1., ..base },
            1 => Face { smile: 1., ..base },
            2 => Face { brow: 1., ..base },
            _ => base,
        };
        let mut extra = [0.; 9];
        if (3..12).contains(&channel) {
            extra[channel - 3] = 1.;
        }
        let mut alt = Mesh::new(&motion::joints(face));
        alt.zone(1);
        head::build_profile(
            &mut alt,
            Profile { face, ..profile },
            FacialPose::from_weights(extra),
        )?;
        if channel >= 12 {
            super::action::deform(&mut alt, profile, channel - 12)?;
        }
        super::base::fit_portrait(&mut alt, profile);
        alt.compact();
        if alt.p.len() != count || alt.uv != mesh.uv[first..first + count] {
            return Err("facial morph topology mismatch".into());
        }
        let mut positions = vec![[0.; 3]; mesh.p.len()];
        let mut normals = positions.clone();
        let b = profile.body;
        for j in 0..count {
            let i = first + j;
            if alt.p[j] == mesh.p[i] && alt.n[j] == mesh.n[i] {
                continue;
            }
            positions[i] = (b.map(alt.p[j]) - b.map(mesh.p[i])).to_array();
            normals[i] = (b.normal(alt.p[j], alt.n[j]) - b.normal(mesh.p[i], mesh.n[i])).to_array();
        }
        targets.push(MorphTarget {
            positions: Some(positions),
            normals: Some(normals),
        });
    }
    Ok(targets)
}
