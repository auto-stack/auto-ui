//! Budgeted large-world 2D chunk streamer (`W2D-21`).
//!
//! Prioritizes nearby chunks within `load_radius_chunks` up to `max_loads_per_frame`
//! and evicts stale chunks outside `evict_radius_chunks` to bound memory and GPU upload cost.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub type ChunkCoord = (i32, i32);

fn default_chunk_edge() -> i32 {
    16
}
fn default_load_radius() -> i32 {
    2
}
fn default_evict_radius() -> i32 {
    3
}
fn default_max_loads() -> usize {
    4
}

/// Configuration for [`ChunkStreamer2d`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkStreamConfig {
    #[serde(default = "default_chunk_edge")]
    pub chunk_edge_tiles: i32,
    #[serde(default = "default_load_radius")]
    pub load_radius_chunks: i32,
    #[serde(default = "default_evict_radius")]
    pub evict_radius_chunks: i32,
    #[serde(default = "default_max_loads")]
    pub max_loads_per_frame: usize,
}

impl Default for ChunkStreamConfig {
    fn default() -> Self {
        Self {
            chunk_edge_tiles: 16,
            load_radius_chunks: 2,
            evict_radius_chunks: 3,
            max_loads_per_frame: 4,
        }
    }
}

/// Per-frame streaming delta produced by [`ChunkStreamer2d::update`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChunkStreamDelta {
    pub loaded: Vec<ChunkCoord>,
    pub evicted: Vec<ChunkCoord>,
    pub active_count: usize,
}

/// Tracks active chunk residency around a moving 2D focus coordinate.
#[derive(Clone, Debug)]
pub struct ChunkStreamer2d {
    config: ChunkStreamConfig,
    world_chunk_bounds: Option<(i32, i32, i32, i32)>,
    active: BTreeSet<ChunkCoord>,
}

impl ChunkStreamer2d {
    pub fn new(config: ChunkStreamConfig) -> Self {
        Self {
            config: ChunkStreamConfig {
                chunk_edge_tiles: config.chunk_edge_tiles.max(1),
                load_radius_chunks: config.load_radius_chunks.max(0),
                evict_radius_chunks: config.evict_radius_chunks.max(config.load_radius_chunks.max(0)),
                max_loads_per_frame: config.max_loads_per_frame.max(1),
            },
            world_chunk_bounds: None,
            active: BTreeSet::new(),
        }
    }

    pub fn with_world_chunks(mut self, min_cx: i32, min_cy: i32, max_cx: i32, max_cy: i32) -> Self {
        self.world_chunk_bounds = Some((min_cx, min_cy, max_cx, max_cy));
        self
    }

    pub fn active_chunks(&self) -> &BTreeSet<ChunkCoord> {
        &self.active
    }

    pub fn config(&self) -> ChunkStreamConfig {
        self.config
    }

    /// Updates active chunk set around `focus_world_pos` and returns loaded/evicted deltas.
    pub fn update(&mut self, focus_world_pos: [f32; 2]) -> ChunkStreamDelta {
        let edge = self.config.chunk_edge_tiles as f32;
        let fcx = (focus_world_pos[0] / edge).floor() as i32;
        let fcy = (focus_world_pos[1] / edge).floor() as i32;
        let r_load = self.config.load_radius_chunks;
        let r_evict = self.config.evict_radius_chunks;

        let mut evicted = Vec::new();
        for &coord in &self.active {
            let dist = (coord.0 - fcx).abs().max((coord.1 - fcy).abs());
            if dist > r_evict {
                evicted.push(coord);
            }
        }
        for c in &evicted {
            self.active.remove(c);
        }

        let mut candidates: Vec<(i32, ChunkCoord)> = Vec::new();
        for dy in -r_load..=r_load {
            for dx in -r_load..=r_load {
                let c = (fcx + dx, fcy + dy);
                if let Some((min_x, min_y, max_x, max_y)) = self.world_chunk_bounds {
                    if c.0 < min_x || c.0 > max_x || c.1 < min_y || c.1 > max_y {
                        continue;
                    }
                }
                if !self.active.contains(&c) {
                    let dist2 = dx * dx + dy * dy;
                    candidates.push((dist2, c));
                }
            }
        }
        candidates.sort_by_key(|&(d, c)| (d, c));

        let mut loaded = Vec::new();
        for (_, c) in candidates.into_iter().take(self.config.max_loads_per_frame) {
            self.active.insert(c);
            loaded.push(c);
        }

        ChunkStreamDelta {
            loaded,
            evicted,
            active_count: self.active.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_streamer_loads_within_budget_and_evicts_far_chunks_on_120x120_world() {
        // 120x120 world with 16-tile chunks => chunk indices 0..=7
        let mut streamer = ChunkStreamer2d::new(ChunkStreamConfig {
            chunk_edge_tiles: 16,
            load_radius_chunks: 1,
            evict_radius_chunks: 2,
            max_loads_per_frame: 4,
        })
        .with_world_chunks(0, 0, 7, 7);

        // Focus near (24, 24) => chunk (1, 1); 3x3 = 9 chunks, capped at 4/frame.
        let d1 = streamer.update([24.0, 24.0]);
        assert_eq!(d1.loaded.len(), 4);
        assert_eq!(d1.loaded[0], (1, 1));
        assert_eq!(d1.evicted.len(), 0);

        let d2 = streamer.update([24.0, 24.0]);
        assert_eq!(d2.loaded.len(), 4);
        assert_eq!(d2.active_count, 8);

        let d3 = streamer.update([24.0, 24.0]);
        assert_eq!(d3.loaded.len(), 1);
        assert_eq!(d3.active_count, 9);

        // Teleport far corner (112, 112) => chunk (7, 7); all 9 old chunks > evict radius 2!
        let d4 = streamer.update([112.0, 112.0]);
        assert_eq!(d4.evicted.len(), 9);
        assert_eq!(d4.loaded.len(), 4);
        assert!(streamer.active_chunks().contains(&(7, 7)));
    }
}
