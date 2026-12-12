//! Deterministic AutoTile solver shared by TileMapV2 runtime mutations and
//! editor terrain brushes. Supports 4-bit Cardinal (16-tile), 8-bit Minimal Blob
//! (47-tile), and cross-terrain Peering Bits matching.

use super::tileset::{AutoTileMode, TileSetV2};

pub const BIT_N: u8 = 1 << 0;
pub const BIT_NE: u8 = 1 << 1;
pub const BIT_E: u8 = 1 << 2;
pub const BIT_SE: u8 = 1 << 3;
pub const BIT_S: u8 = 1 << 4;
pub const BIT_SW: u8 = 1 << 5;
pub const BIT_W: u8 = 1 << 6;
pub const BIT_NW: u8 = 1 << 7;

/// 8-neighbor offsets ordered `[N, NE, E, SE, S, SW, W, NW]`.
pub const NEIGHBORS_8: [[i32; 2]; 8] = [
    [0, -1],
    [1, -1],
    [1, 0],
    [1, 1],
    [0, 1],
    [-1, 1],
    [-1, 0],
    [-1, -1],
];

/// Compute the 4-bit cardinal mask (`N=1, E=2, S=4, W=8`, range `0..=15`).
pub const fn cardinal_mask(n: bool, e: bool, s: bool, w: bool) -> u8 {
    (if n { 1 } else { 0 })
        | (if e { 2 } else { 0 })
        | (if s { 4 } else { 0 })
        | (if w { 8 } else { 0 })
}

/// Compute the canonical 8-bit Minimal Blob47 mask from `[N, NE, E, SE, S, SW, W, NW]`.
/// Diagonal corners count only when both adjacent cardinal neighbors match.
pub const fn blob47_mask(neighbors: [bool; 8]) -> u8 {
    let n = neighbors[0];
    let ne = neighbors[1] && n && neighbors[2];
    let e = neighbors[2];
    let se = neighbors[3] && e && neighbors[4];
    let s = neighbors[4];
    let sw = neighbors[5] && s && neighbors[6];
    let w = neighbors[6];
    let nw = neighbors[7] && n && neighbors[6];
    (if n { BIT_N } else { 0 })
        | (if ne { BIT_NE } else { 0 })
        | (if e { BIT_E } else { 0 })
        | (if se { BIT_SE } else { 0 })
        | (if s { BIT_S } else { 0 })
        | (if sw { BIT_SW } else { 0 })
        | (if w { BIT_W } else { 0 })
        | (if nw { BIT_NW } else { 0 })
}

/// All 47 canonical Blob47 bitmasks in ascending numerical order.
pub const BLOB47_CANONICAL_MASKS: [u8; 47] = build_blob47_table();

const fn is_canonical_blob47(m: u8) -> bool {
    let n = (m & BIT_N) != 0;
    let e = (m & BIT_E) != 0;
    let s = (m & BIT_S) != 0;
    let w = (m & BIT_W) != 0;
    if (m & BIT_NE) != 0 && !(n && e) {
        return false;
    }
    if (m & BIT_SE) != 0 && !(s && e) {
        return false;
    }
    if (m & BIT_SW) != 0 && !(s && w) {
        return false;
    }
    if (m & BIT_NW) != 0 && !(n && w) {
        return false;
    }
    true
}

const fn build_blob47_table() -> [u8; 47] {
    let mut table = [0u8; 47];
    let mut out = 0usize;
    let mut raw = 0u16;
    while raw < 256 {
        let m = raw as u8;
        if is_canonical_blob47(m) {
            table[out] = m;
            out += 1;
        }
        raw += 1;
    }
    table
}

/// Map a canonical Blob47 mask to its `0..47` index.
pub fn blob47_index(mask: u8) -> Option<usize> {
    BLOB47_CANONICAL_MASKS.binary_search(&mask).ok()
}

/// Returns `(cx, cy)` and its 8 neighbors (3x3 dirty region after mutating one cell).
pub fn dirty_neighborhood(cx: i32, cy: i32) -> [[i32; 2]; 9] {
    [
        [cx, cy],
        [cx, cy - 1],
        [cx + 1, cy - 1],
        [cx + 1, cy],
        [cx + 1, cy + 1],
        [cx, cy + 1],
        [cx - 1, cy + 1],
        [cx - 1, cy],
        [cx - 1, cy - 1],
    ]
}

/// Solve the resulting `tile_id` for `(cx, cy)` given `terrain_set_id` and a
/// neighborhood terrain sampler.
pub fn solve_cell(
    tileset: &TileSetV2,
    terrain_set_id: u16,
    terrain_at: impl Fn(i32, i32) -> Option<u8>,
    cx: i32,
    cy: i32,
) -> Option<u32> {
    let set = tileset.terrain_set(terrain_set_id)?;
    let center = terrain_at(cx, cy)?;
    let default_tile = set
        .terrains
        .iter()
        .find(|t| t.id == center)
        .map(|t| t.default_tile);

    match set.mode {
        AutoTileMode::Cardinal4 => {
            let n = terrain_at(cx, cy - 1) == Some(center);
            let e = terrain_at(cx + 1, cy) == Some(center);
            let s = terrain_at(cx, cy + 1) == Some(center);
            let w = terrain_at(cx - 1, cy) == Some(center);
            let mask = cardinal_mask(n, e, s, w);
            set.rules
                .iter()
                .find(|r| r.terrain == center && r.mask == Some(mask))
                .map(|r| r.tile_id)
                .or(default_tile)
        }
        AutoTileMode::Blob47 => {
            let mut flags = [false; 8];
            for (i, [dx, dy]) in NEIGHBORS_8.iter().enumerate() {
                flags[i] = terrain_at(cx + dx, cy + dy) == Some(center);
            }
            let mask = blob47_mask(flags);
            set.rules
                .iter()
                .find(|r| r.terrain == center && r.mask == Some(mask))
                .map(|r| r.tile_id)
                .or(default_tile)
        }
        AutoTileMode::TerrainPeering => {
            let mut neigh = [None; 8];
            for (i, [dx, dy]) in NEIGHBORS_8.iter().enumerate() {
                neigh[i] = terrain_at(cx + dx, cy + dy);
            }
            let mut best: Option<(usize, u32)> = None;
            for rule in &set.rules {
                if rule.terrain != center {
                    continue;
                }
                let Some(peering) = rule.peering else {
                    continue;
                };
                let mut matches = true;
                let mut specificity = 0usize;
                for (req, actual) in peering.iter().zip(neigh.iter()) {
                    if let Some(expected) = req {
                        if *actual != Some(*expected) {
                            matches = false;
                            break;
                        }
                        specificity += 1;
                    }
                }
                if matches && best.is_none_or(|(best_spec, _)| specificity > best_spec) {
                    best = Some((specificity, rule.tile_id));
                }
            }
            best.map(|(_, id)| id).or(default_tile)
        }
    }
}
