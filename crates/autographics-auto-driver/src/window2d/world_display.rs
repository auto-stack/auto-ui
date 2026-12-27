//! Project committed occupancy and transient drag anchors into the existing
//! entity pass. Neither the tile map nor the simulation is mutated here.

use super::{frame_uv, BuilderHud, Polygon2d, TileMapV2Entity, TileMapV2Renderer, Window2dSession};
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
        hud: Option<&BuilderHud>,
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
        let mut draw = |[x, y]: [i32; 2], footprint: [i32; 2], rect: [u32; 4], ghost: bool| {
            let width = footprint[0] as f32 * grid.tile_w;
            let height = footprint[1] as f32 * grid.tile_h;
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
                rect,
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
                    let anchor = [code % 256 - 128, code / 256 - 128];
                    if let Some(hud) = hud {
                        let kind = state.get(&format!("kind/{code}")).copied().unwrap_or(0);
                        if let Some(card) = hud.tools.get((kind as usize).wrapping_sub(1)) {
                            draw(anchor, [card.size; 2], card.rect, false);
                        }
                    } else {
                        draw(anchor, footprint, display.built_rect, false);
                    }
                }
            }
        }
        if let Some(hud) = hud {
            if let Some(tool) = hud.tools.get(hud.selected) {
                for item in &hud.previews {
                    draw(item.anchor, [item.size; 2], tool.rect, true);
                }
            }
        } else {
            for &anchor in preview {
                draw(anchor, footprint, display.preview_rect, true);
            }
        }
        Ok(entities)
    }

    pub(super) fn builder_markers(&self, hud: &BuilderHud, polys: &mut Vec<Polygon2d>) {
        let [w, h] = self.viewport.map(|n| n as f32);
        let grid = self.map.projection();
        let sx = w / self.cam.width;
        let sy = h / self.cam.height;
        for item in &hud.previews {
            let [x, y] = self.map.cell_to_world(item.anchor[0], item.anchor[1], 0.);
            let left = (x - grid.tile_w * 0.5 - self.cam.left) * sx;
            let top = (y - grid.tile_h * 0.5 - self.cam.top) * sy;
            let right = left + item.size as f32 * grid.tile_w * sx;
            let bottom = top + item.size as f32 * grid.tile_h * sy;
            let [r, g, b] = if item.reason != 0 {
                [1., 0.055, 0.08]
            } else if hud.selected == hud.tools.len() {
                [1., 0.5, 0.04]
            } else {
                [0.1, 0.97, 0.56]
            };
            let mut fill = |a, y0, c, d, alpha| {
                polys.push(Polygon2d {
                    points: vec![[a, y0], [c, y0], [c, d], [a, d]],
                    fill_color: [r, g, b, alpha],
                    outline_color: [0.; 4],
                    outline_width: 0.,
                })
            };
            let edge = (h / 352.).clamp(1., 4.).min((right - left) * 0.2);
            fill(left, top, right, bottom, 0.21);
            fill(left, top, right, top + edge, 1.);
            fill(left, bottom - edge, right, bottom, 1.);
            fill(left, top, left + edge, bottom, 1.);
            fill(right - edge, top, right, bottom, 1.);
        }
    }
}
