//! Interactive layered BGM mixer with smooth multi-track crossfading (`W2D-21`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

fn default_weight_zero() -> f32 {
    0.0
}

/// Declarative specification for a synchronized BGM stem layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BgmLayerSpec {
    pub name: String,
    pub sound_key: String,
    #[serde(default = "default_weight_zero")]
    pub initial_weight: f32,
}

/// Runtime blend state for one BGM stem layer.
#[derive(Clone, Debug, PartialEq)]
pub struct LayeredBgmState {
    pub sound_key: String,
    pub weight: f32,
    pub target_weight: f32,
    pub fade_rate: f32,
}

/// Coordinates smooth crossfades across gameplay music layers (`explore`, `dusk`, `combat`).
#[derive(Clone, Debug, Default)]
pub struct LayeredBgmMixer {
    layers: BTreeMap<String, LayeredBgmState>,
}

impl LayeredBgmMixer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_layer(
        &mut self,
        name: impl Into<String>,
        sound_key: impl Into<String>,
        initial_weight: f32,
    ) {
        let w = initial_weight.clamp(0.0, 1.0);
        self.layers.insert(
            name.into(),
            LayeredBgmState {
                sound_key: sound_key.into(),
                weight: w,
                target_weight: w,
                fade_rate: 0.0,
            },
        );
    }

    pub fn transition_to(&mut self, targets: &[(&str, f32)], fade_sec: f32) {
        for (name, target) in targets {
            if let Some(st) = self.layers.get_mut(*name) {
                let tgt = target.clamp(0.0, 1.0);
                st.target_weight = tgt;
                if fade_sec <= 1e-4 {
                    st.weight = tgt;
                    st.fade_rate = 0.0;
                } else {
                    st.fade_rate = (tgt - st.weight).abs() / fade_sec;
                }
            }
        }
    }

    pub fn transition_map(&mut self, targets: &BTreeMap<String, f32>, fade_sec: f32) {
        let pairs: Vec<(&str, f32)> = targets.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        self.transition_to(&pairs, fade_sec);
    }

    pub fn step(&mut self, dt: f32) -> BTreeMap<String, f32> {
        let dt = dt.max(0.0);
        for st in self.layers.values_mut() {
            let diff = st.target_weight - st.weight;
            if diff.abs() <= 1e-5 || st.fade_rate <= 0.0 {
                if st.fade_rate <= 0.0 && diff.abs() > 1e-5 {
                    st.weight = st.target_weight;
                } else {
                    st.weight = st.target_weight;
                }
            } else {
                let max_step = st.fade_rate * dt;
                if diff.abs() <= max_step {
                    st.weight = st.target_weight;
                } else {
                    st.weight += diff.signum() * max_step;
                }
            }
        }
        self.weights()
    }

    pub fn weights(&self) -> BTreeMap<String, f32> {
        self.layers
            .iter()
            .map(|(k, v)| (k.clone(), v.weight))
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layered_bgm_crossfades_explore_to_dusk_to_combat_smoothly() {
        let mut mixer = LayeredBgmMixer::new();
        mixer.add_layer("explore", "bgm_explore", 1.0);
        mixer.add_layer("dusk", "bgm_dusk", 0.0);
        mixer.add_layer("combat", "bgm_combat", 0.0);

        mixer.transition_to(&[("explore", 0.0), ("dusk", 1.0)], 1.0);
        let mid = mixer.step(0.5);
        assert!((mid["explore"] - 0.5).abs() < 1e-3);
        assert!((mid["dusk"] - 0.5).abs() < 1e-3);

        let end = mixer.step(0.5);
        assert!((end["explore"] - 0.0).abs() < 1e-4);
        assert!((end["dusk"] - 1.0).abs() < 1e-4);

        mixer.transition_to(&[("dusk", 0.0), ("combat", 1.0)], 0.5);
        for _ in 0..5 {
            mixer.step(0.1);
        }
        let w = mixer.weights();
        assert!((w["dusk"] - 0.0).abs() < 1e-4);
        assert!((w["combat"] - 1.0).abs() < 1e-4);
    }
}
