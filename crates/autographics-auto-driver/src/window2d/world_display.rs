//! Project committed occupancy and transient drag anchors into the existing
//! entity pass. Neither the tile map nor the simulation is mutated here.

use super::{frame_uv, TileMapV2Entity, TileMapV2Renderer, Window2dSession};
use serde::Deserialize;
use std::ops::Bound::{Included, Unbounded};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldDisplayConfig {
    pub owner_prefix: String,
    pub atlas: String,
    pub built_rect: [u32; 4],
    pub preview_rect: [u32; 4],
}

impl WorldDisplayConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.owner_prefix.trim().is_empty() || self.atlas.trim().is_empty() {
            return Err("world display requires owner_prefix and atlas".into());
        }
        for [x, y, w, h] in [self.built_rect, self.preview_rect] {
            if w == 0 || h == 0 || x.checked_add(w).is_none() || y.checked_add(h).is_none() {
                return Err("world display requires valid nonempty atlas rectangles".into());
            }
        }
        Ok(())
    }
}

impl Window2dSession {
    pub(super) fn with_world_visuals(
        &self,
        mut entities: Vec<TileMapV2Entity>,
        renderer: &TileMapV2Renderer,
    ) -> Result<Vec<TileMapV2Entity>, String> {
        let Some((display, footprint, state, preview)) = self.world_visuals() else {
            return Ok(entities);
        };
        let [w, h] = *renderer
            .atlas_sizes()
            .get(&display.atlas)
            .ok_or_else(|| format!("unknown world display atlas {}", display.atlas))?;
        for rect in [display.built_rect, display.preview_rect] {
            frame_uv(rect, w, h, false).map_err(|e| format!("world display: {e}"))?;
        }

        let grid = self.map.projection();
        let width = footprint[0] as f32 * grid.tile_w;
        let height = footprint[1] as f32 * grid.tile_h;
        let mut draw = |[x, y]: [i32; 2], ghost: bool| {
            let [cx, cy] = self.map.cell_to_world(x, y, 0.0);
            let left = cx - grid.tile_w * 0.5;
            let top = cy - grid.tile_h * 0.5;
            if left + width <= self.cam.left
                || left >= self.cam.left + self.cam.width
                || top + height <= self.cam.top
                || top >= self.cam.top + self.cam.height
            {
                return;
            }
            entities.push(TileMapV2Entity {
                atlas: display.atlas.clone(),
                rect: if ghost {
                    display.preview_rect
                } else {
                    display.built_rect
                },
                world_pos: [left + width * 0.5, top + height * 0.5],
                size: [width, height],
                // Preview goes above all committed entities, still below UI.
                foot_y: if ghost { f32::MAX } else { top + height },
                flip_x: false,
                color: if ghost {
                    [1.0, 1.0, 1.0, 0.65]
                } else {
                    [1.0; 4]
                },
            });
        };

        // Seek directly to the occupancy keys. Every cell carries its anchor's
        // one-based token, so only the matching anchor emits a sprite.
        let prefix = display.owner_prefix.as_str();
        for (key, &token) in state.range::<str, _>((Included(prefix), Unbounded)) {
            let Some(suffix) = key.strip_prefix(prefix) else {
                break;
            };
            if token <= 0
                || (suffix.starts_with('0') && suffix.len() != 1)
                || !suffix.bytes().all(|b| b.is_ascii_digit())
            {
                continue;
            }
            if let Ok(cell) = suffix.parse::<u16>() {
                let code = i32::from(cell);
                if code + 1 == token {
                    draw([code % 256 - 128, code / 256 - 128], false);
                }
            }
        }
        for &anchor in preview {
            draw(anchor, true);
        }
        Ok(entities)
    }
}
