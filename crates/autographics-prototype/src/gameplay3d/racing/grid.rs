//! Deterministic RNG (`SplitMix64`) and staggered dual-column starting grid.

use serde::{Deserialize, Serialize};

/// Fast, deterministic, zero-dependency PRNG.
#[derive(Clone, Debug)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform float in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        let upper = (self.next_u64() >> 40) as u32;
        upper as f32 / ((1u32 << 24) as f32)
    }

    /// Uniform integer in `0..bound`. Returns `0` when `bound == 0`.
    pub fn below(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        (self.next_u64() % (bound as u64)) as usize
    }
}

/// Staggered two-column starting grid geometry behind the start/finish line.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GridConfig {
    pub first_row_gap: f32,
    pub row_spacing: f32,
    pub lateral: f32,
    pub stagger: f32,
}

impl Default for GridConfig {
    fn default() -> Self {
        Self {
            first_row_gap: 8.0,
            row_spacing: 8.0,
            lateral: 2.6,
            stagger: 4.0,
        }
    }
}

/// Computes `(s_offset_negative, d)` for `field_size` grid positions behind `s = 0`.
pub fn grid_slots(field_size: usize, cfg: &GridConfig) -> Vec<(f32, f32)> {
    (0..field_size)
        .map(|i| {
            let row = (i / 2) as f32;
            let col = (i % 2) as f32;
            let s = -(cfg.first_row_gap + row * cfg.row_spacing + col * cfg.stagger);
            let d = if i % 2 == 0 {
                cfg.lateral
            } else {
                -cfg.lateral
            };
            (s, d)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_slots_are_distinct_behind_line_in_two_columns() {
        let cfg = GridConfig::default();
        let slots = grid_slots(10, &cfg);
        assert_eq!(slots.len(), 10);
        for (i, &(s, d)) in slots.iter().enumerate() {
            assert!(s < 0.0, "slot {i} must be behind start line: {s}");
            if i % 2 == 0 {
                assert!((d - cfg.lateral).abs() < 1e-6);
            } else {
                assert!((d + cfg.lateral).abs() < 1e-6);
            }
        }
        for i in 0..slots.len() {
            for j in (i + 1)..slots.len() {
                let ds = slots[i].0 - slots[j].0;
                let dd = slots[i].1 - slots[j].1;
                assert!(
                    ds * ds + dd * dd > 1.0,
                    "slots {i} and {j} overlap: {:?} vs {:?}",
                    slots[i],
                    slots[j]
                );
            }
        }
    }

    #[test]
    fn splitmix64_is_deterministic_and_bounded() {
        let mut a = SplitMix64::new(42);
        let mut b = SplitMix64::new(42);
        for _ in 0..16 {
            assert_eq!(a.next_u64(), b.next_u64());
            let f = a.next_f32();
            assert!((0.0..1.0).contains(&f));
            assert_eq!(f, b.next_f32());
            let idx = a.below(7);
            assert!(idx < 7);
            assert_eq!(idx, b.below(7));
        }
    }
}
