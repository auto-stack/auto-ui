//! Adult HM08 surface shapes baked by docs/research/age-hm08-shapes.py.
//! Each channel stores offsets from the same neutral control cage, in metres.
//! Joint transforms, vertex order, skin rows and UV corners remain unchanged.

use super::cage;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

const NAMES: [&str; 5] = ["athletic", "stocky", "slender", "curvy", "broad"];
const DATA: &[u8] = include_bytes!("hm08.hms");
/// Fingerprint of the compiled displacement library for model identity.
pub const SHA256: &str = "914b15214b48079d263f78bcc588bff29ddb40c4d39e17b772cf845b1f3700e4";

/// Each control is in 0..=1. The unused fraction retains the neutral cage.
/// When the sum exceeds one the weights are divided by their sum, keeping
/// combinations inside the convex hull of the authored shapes.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Shapes {
    pub athletic: f32,
    pub stocky: f32,
    pub slender: f32,
    pub curvy: f32,
    pub broad: f32,
}

impl Shapes {
    fn values(self) -> [f32; NAMES.len()] {
        [
            self.athletic,
            self.stocky,
            self.slender,
            self.curvy,
            self.broad,
        ]
    }

    pub fn validate(self) -> Result<(), String> {
        for (name, value) in NAMES.into_iter().zip(self.values()) {
            if !(0.0..=1.0).contains(&value) {
                return Err(format!("shapes.{name} must be in 0..=1"));
            }
        }
        Ok(())
    }

    pub(super) fn deform(self, subdivide: bool) -> Vec<Vec3> {
        let weights = self.values();
        let sum = weights.iter().sum::<f32>().max(1.);
        let mut points = cage::source(subdivide).p.clone();
        for (i, w) in weights.into_iter().enumerate() {
            if w > 0. {
                let amount = w / sum;
                for (p, &d) in points.iter_mut().zip(delta(i, subdivide)) {
                    *p += amount * d;
                }
            }
        }
        points
    }
}

fn delta(index: usize, subdivide: bool) -> &'static [Vec3] {
    static LOW: OnceLock<[Vec<Vec3>; NAMES.len()]> = OnceLock::new();
    static HIGH: [OnceLock<Vec<Vec3>>; NAMES.len()] = [const { OnceLock::new() }; NAMES.len()];
    let low = &LOW.get_or_init(decode)[index];
    if !subdivide {
        return low;
    }
    // Catmull-Clark is linear. Apply the production subdivision stencil once
    // to the deltas of each requested channel, sharing results across actors.
    HIGH[index].get_or_init(|| {
        let mut control = cage::source(false).clone();
        control.p.clone_from(low);
        control.subdivide().p
    })
}

// Embedded HMS1 is indexed by the pinned HMQ1 cage. A sparse record contains
// two mirror-related vertex IDs and five signed XYZ displacements in 10 µm.
fn decode() -> [Vec<Vec3>; NAMES.len()] {
    let word = |i: usize| u32::from_le_bytes(DATA[i..i + 4].try_into().unwrap()) as usize;
    assert_eq!(&DATA[..4], b"HMS1");
    let count = word(4);
    assert_eq!(count, cage::source(false).p.len());
    assert_eq!(word(8), NAMES.len());
    assert_eq!(word(16), 100_000);
    let digest: [u8; 32] = Sha256::digest(cage::DATA).into();
    assert_eq!(&DATA[20..52], &digest);
    for (i, name) in NAMES.iter().enumerate() {
        let start = 52 + 8 * i;
        assert_eq!(
            std::str::from_utf8(&DATA[start..start + 8])
                .unwrap()
                .trim_end_matches('\0'),
            *name
        );
    }
    let records = &DATA[52 + 8 * NAMES.len()..];
    let stride = 4 + 6 * NAMES.len();
    assert_eq!(records.len(), stride * word(12));
    let mut targets = std::array::from_fn(|_| vec![Vec3::ZERO; count]);
    for record in records.chunks_exact(stride) {
        let left = u16::from_le_bytes([record[0], record[1]]) as usize;
        let right = u16::from_le_bytes([record[2], record[3]]) as usize;
        for (target, bytes) in targets.iter_mut().zip(record[4..].chunks_exact(6)) {
            let offset = Vec3::from_array(std::array::from_fn(|i| {
                f32::from(i16::from_le_bytes([bytes[i * 2], bytes[i * 2 + 1]])) / 100_000.
            }));
            target[left] = offset;
            target[right] = Vec3::new(-offset.x, offset.y, offset.z);
        }
    }
    targets
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    #[test]
    fn neutral_defaults_validation_and_continuous_blending() {
        let neutral = Shapes::default();
        let p = &cage::source(false).p;
        assert_eq!(&neutral.deform(false), p);
        assert_eq!(
            serde_json::from_value::<Shapes>(json!({})).unwrap(),
            neutral
        );
        assert!(serde_json::from_value::<Shapes>(json!({"stockier":0.8})).is_err());
        for name in NAMES {
            for value in [-0.01, 1.01] {
                let shape: Shapes = serde_json::from_value(json!({(name):value})).unwrap();
                assert!(shape.validate().unwrap_err().contains(name));
            }
        }
        assert!(Shapes {
            broad: f32::NAN,
            ..neutral
        }
        .validate()
        .is_err());
        let mix: Shapes = serde_json::from_value(json!({"athletic":0.25,"curvy":0.5})).unwrap();
        let shape = mix.deform(false);
        for (i, v) in shape.iter().enumerate() {
            let expected = p[i] + delta(0, false)[i] * 0.25 + delta(3, false)[i] * 0.5;
            assert!(v.abs_diff_eq(expected, 1e-6));
        }
        let saturated = Shapes {
            athletic: 1.,
            stocky: 1.,
            ..neutral
        };
        let midpoint = Shapes {
            athletic: 0.5,
            stocky: 0.5,
            ..neutral
        };
        assert_eq!(saturated.deform(false), midpoint.deform(false));
    }

    #[test]
    fn library_is_pinned_mirrored_and_preserves_distal_anchors() {
        assert_eq!(format!("{:x}", Sha256::digest(DATA)), SHA256);
        let low = &cage::source(false).p;
        // The differential solve can leave sub-nanometre noise on the midline.
        let key = |p: Vec3| {
            p.to_array()
                .map(|x| if x.abs() < 1e-8 { 0 } else { x.to_bits() })
        };
        let lookup: BTreeMap<_, _> = low.iter().enumerate().map(|(i, &v)| (key(v), i)).collect();
        let reflect = Vec3::new(-1., 1., 1.);
        for i in 0..NAMES.len() {
            let offsets = delta(i, false);
            for (j, &p) in low.iter().enumerate() {
                let other = lookup[&key(p * reflect)];
                assert_eq!(offsets[j] * reflect, offsets[other]);
            }
            for fine in [false, true] {
                let src = cage::source(fine);
                let offsets = delta(i, fine);
                assert_eq!(offsets.len(), src.p.len());
                for (&v, &d) in src.p.iter().zip(offsets) {
                    assert!(d.is_finite() && d.length() < 0.06);
                    if v.x.abs() >= 0.69 || v.y < 0.12 || v.y >= 1.56 {
                        assert_eq!(d, Vec3::ZERO);
                    }
                    assert!(v.x * (v.x + d.x) >= -1e-12);
                }
            }
        }
    }

    #[test]
    fn controls_have_distinct_torso_and_pelvic_proportions() {
        let source = &cage::source(false).p;
        let width = |d: Option<usize>, y: f32| {
            source
                .iter()
                .enumerate()
                .filter(|(_, p)| (p.y - y).abs() < 0.025 && p.x.abs() < 0.22)
                .map(|(i, p)| p.x + d.map_or(0., |j| delta(j, false)[i].x))
                .fold(0f32, f32::max)
                * 2.
        };
        let (hips, waist, chest) = (0.95, 1.15, 1.31);
        assert!(width(Some(0), chest) > width(None, chest) + 0.035);
        assert!(width(Some(0), waist) < width(None, waist) - 0.012);
        assert!(width(Some(1), waist) > width(None, waist) + 0.07);
        assert!(width(Some(2), waist) < width(None, waist) - 0.036);
        assert!(width(Some(3), hips) > width(None, hips) + 0.05);
        assert!(width(Some(4), chest) > width(None, chest) + 0.06);
    }

    #[test]
    fn mixing_then_subdividing_matches_cached_fine_offsets() {
        let s = Shapes {
            athletic: 0.35,
            stocky: 0.2,
            slender: 0.1,
            curvy: 0.3,
            broad: 0.4,
        };
        let mut low = cage::source(false).clone();
        low.p = s.deform(false);
        let reference = low.subdivide();
        let fine = cage::source(true);
        let mixed = s.deform(true);
        assert_eq!(mixed.len(), reference.p.len());
        assert!(
            reference.faces == fine.faces && reference.uv == fine.uv && reference.rows == fine.rows
        );
        for (&a, &b) in mixed.iter().zip(&reference.p) {
            assert!(a.abs_diff_eq(b, 2e-6));
        }
        for q in &fine.faces {
            let normal = |v: &[Vec3]| {
                let [a, b, c, d] = q.map(|i| v[i]);
                (c - a).cross(d - b)
            };
            assert!(normal(&mixed).dot(normal(&fine.p)) > 0.);
        }
    }
}
