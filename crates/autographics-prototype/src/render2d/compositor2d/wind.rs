use serde::{Deserialize, Serialize};

/// Wind travels clockwise from +X. Strength is peak tip displacement per
/// unit of plant height, speed is radians per second, gust in [0, 1].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Wind2d {
    pub angle: f32,
    pub strength: f32,
    pub speed: f32,
    pub gust: f32,
    pub regions: Vec<WindRegion2d>,
}

impl Default for Wind2d {
    fn default() -> Self {
        Self {
            angle: 12.0,
            strength: 0.085,
            speed: 1.85,
            gust: 0.35,
            regions: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindRegion2d {
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub angle: f32,
    pub strength: f32,
    #[serde(default)]
    pub feather: f32,
}

impl Wind2d {
    /// Smoothly blend adjacent winds in vector space across the border.
    pub fn velocity_at(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let velocity = |degrees: f32, strength: f32| {
            let (s, c) = degrees.to_radians().sin_cos();
            [c * strength.clamp(0.0, 0.65), s * strength.clamp(0.0, 0.65)]
        };
        let mut v = velocity(self.angle, self.strength);
        for r in &self.regions {
            let d = (x - r.min[0])
                .min(y - r.min[1])
                .min(r.max[0] - x)
                .min(r.max[1] - y);
            if d < 0.0 {
                continue;
            }
            let weight = if r.feather > 0.0 {
                (d / r.feather).min(1.0)
            } else {
                1.0
            };
            let target = velocity(r.angle, r.strength);
            for i in 0..2 {
                v[i] += (target[i] - v[i]) * weight;
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn feathered_wind_is_continuous_at_border() {
        let wind = Wind2d {
            angle: 0.0,
            strength: 0.2,
            regions: vec![WindRegion2d {
                min: [0.0, 0.0],
                max: [10.0, 10.0],
                angle: 90.0,
                strength: 0.4,
                feather: 2.0,
            }],
            ..Default::default()
        };
        assert_eq!(wind.velocity_at([-1.0, 2.0]), wind.velocity_at([0.0, 2.0]));
        let v = wind.velocity_at([1.0, 2.0]);
        assert!((v[0] - 0.1).abs() < 0.001 && (v[1] - 0.2).abs() < 0.001);
        assert!((wind.velocity_at([5.0, 5.0])[1] - 0.4).abs() < 0.001);
    }
}
