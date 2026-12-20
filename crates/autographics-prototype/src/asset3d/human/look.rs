//! Optional art-directed adult silhouettes, evaluated in canonical HM08
//! coordinates. Keep the same bone order, UV ids and control vertices.
use super::{groom::Style, smooth};
use glam::{vec3, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sex {
    Male,
    #[default]
    Female,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Look {
    pub sex: Sex,
    pub hair: Style,
    pub robe: bool,
    pub frame: f32,
    pub angularity: f32,
    pub stubble: f32,
    pub eye_tilt: f32,
    pub eye_open: f32,
    pub nose_tip: f32,
    pub lip_fullness: f32,
    pub mouth_width: f32,
    pub brow_tilt: f32,
    pub lip_tint: f32,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            sex: Sex::Female,
            hair: Style::Part,
            robe: false,
            frame: 0.5,
            angularity: 0.,
            stubble: 0.,
            eye_tilt: 0.,
            eye_open: 0.,
            nose_tip: 0.,
            lip_fullness: 0.,
            mouth_width: 0.,
            brow_tilt: 0.,
            lip_tint: 0.,
        }
    }
}
impl Look {
    pub fn validate(self) -> Result<(), String> {
        for (name, v) in [
            ("angularity", self.angularity),
            ("eye_tilt", self.eye_tilt),
            ("eye_open", self.eye_open),
            ("nose_tip", self.nose_tip),
            ("lip_fullness", self.lip_fullness),
            ("mouth_width", self.mouth_width),
            ("brow_tilt", self.brow_tilt),
            ("lip_tint", self.lip_tint),
        ] {
            if !(-1.0..=1.).contains(&v) {
                return Err(format!("look.{name} must be in -1..1"));
            }
        }
        if !(0.0..=1.).contains(&self.frame) || !(0.0..=1.).contains(&self.stubble) {
            return Err("look.frame and look.stubble must be in 0..1".into());
        }
        Ok(())
    }
    pub(super) fn build(self) -> f32 {
        self.frame * 0.35 + if self.sex == Sex::Male { 0.65 } else { 0. }
    }
    // Carry the entire arm, including the wrist and digit anchors, through
    // this transform. The neck and head do not inherit the shoulder offset.
    pub(super) fn skeleton(self, mut v: Vec3) -> Vec3 {
        let b = self.build();
        let x = v.x.abs();
        let shoulder =
            smooth(1.10, 1.41, v.y) * (1. - smooth(1.52, 1.57, v.y) * (1. - smooth(0.08, 0.14, x)));
        let socket = smooth(0.043, 0.207, x) * shoulder;
        v.y -= (0.011 + 0.005 * (1. - b)) * socket;
        v.x += shoulder * v.x.clamp(-0.19, 0.19) * (0.091 * b - 0.089);
        v.x += (x - 0.19).max(0.) * v.x.signum() * shoulder * (0.032 * b - 0.050);
        v
    }
    pub(super) fn body(self, mut v: Vec3) -> Vec3 {
        let b = self.build();
        let x = v.x.abs();
        let y = v.y;
        if y > 1.542 && x < 0.118 {
            return v;
        }
        let band = |a, b, c, d| smooth(a, b, y) * (1. - smooth(c, d, y));
        let trunk = band(0.75, 0.96, 1.34, 1.47) * (1. - smooth(0.168, 0.24, x));
        let upper = band(1.05, 1.18, 1.37, 1.455);
        let front = smooth(0.018, 0.127, v.z);
        let waist = band(0.87, 1.05, 1.19, 1.34);
        let hip = band(0.52, 0.83, 0.94, 1.085);
        // Fill the waist gently and keep the chest centred over the pelvis.
        // Retain the original spine and the hip-to-leg transition.
        v.x *= 1.
            + trunk * ((-0.025 + 0.083 * b) * waist + 0.036 * b * upper)
            + hip * (0.009 - 0.031 * b);
        let pec = (-((y - 1.31) / 0.087).powi(2) - ((x - 0.086) / 0.054).powi(2)).exp();
        v.z -= front * trunk * ((0.016 + 0.018 * b) * pec + 0.018 * upper + 0.011 * waist);
        v.z -= trunk * 0.009 * b * (1. - front);
        let arm = smooth(0.177, 0.268, x) * (1. - smooth(0.60, 0.737, x)) * smooth(1.20, 1.36, y);
        let muscle = arm * (-0.105 + 0.117 * b);
        v.y += muscle * (y - 1.456);
        v.z += muscle * v.z;
        let neck = band(1.415, 1.487, 1.525, 1.542) * (1. - smooth(0.064, 0.109, x));
        v.x *= 1. + neck * (0.147 * b - 0.14);
        self.skeleton(v)
    }
    // Cloth ease around the knees and calves. Preserve the underlying
    // control cage. The folds are in bind space, so they follow skinning.
    pub(super) fn trouser(self, v: Vec3, n: Vec3) -> Vec3 {
        let y = v.y;
        if y > 0.97 {
            return v;
        }
        let x = v.x.abs();
        let front = smooth(-0.02, 0.054, v.z);
        let leg = smooth(0.092, 0.168, y) * (1. - smooth(0.68, 0.913, y)) * smooth(0.005, 0.055, x);
        let turn = (y * 87. + v.x * 13. + v.z * 41.).sin();
        let knee = (-((y - 0.49) / 0.068).powi(2)).exp();
        let ankle = (-((y - 0.213) / 0.093).powi(2)).exp();
        let calf = (-((y - 0.36) / 0.079).powi(2)).exp();
        let allowance = 0.005 - 0.010 * calf
            + 0.003 * knee
            + 0.014 * (1. - smooth(0.23, 0.35, y))
            + 0.004 * turn * (ankle + knee * (1. - front * 0.71));
        let fold = 0.0038 * (y * 132. + x * 17.).cos() * ankle;
        let mut q = v + leg * (n * (allowance + fold) + vec3(0., 0., 0.003 * front * knee));
        let fly = smooth(0.735, 0.818, y)
            * (1. - smooth(0.92, 0.968, y))
            * (1. - smooth(0.025, 0.10, x))
            * front;
        q.z += (0.106 - 1.25 * x * x - q.z) * fly;
        q
    }
}
