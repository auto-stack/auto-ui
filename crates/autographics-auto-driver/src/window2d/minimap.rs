//! Optional terrain illustration for the live HUD. The map, markers and frame
//! share a single HUD transform, including pillarbox and letterbox offsets.
use super::*;
use agp::render2d::{camera2d::StretchViewportResult, LayerPass};

type Color = [f32; 4];
const INK: Color = [0.024, 0.013, 0.015, 1.0];
const JADE: Color = [0.014, 0.095, 0.079, 1.0];
const BRASS: Color = [0.74, 0.39, 0.105, 1.0];
const CREAM: Color = [1.0, 0.845, 0.427, 1.0];
const SKY: Color = [0.16, 0.95, 1.0, 1.0];
const CORAL: Color = [0.94, 0.075, 0.042, 1.0];

fn anchor(cfg: &Minimap2dConfig, stretch: StretchViewportResult) -> Option<[f32; 4]> {
    let [x, y, w, h] = cfg.anchor_px;
    let [ox, oy, rw, rh] = stretch.render_rect_px;
    let [sx, sy] = stretch.scale;
    let w = (w * sx).min(rw * 0.35);
    let h = (h * sy).min(rh * 0.35);
    if w < 42.0 || h < 32.0 {
        return None;
    }
    Some([
        ox + (x * sx).clamp(1., rw - w - 1.),
        oy + (y * sy).clamp(1., rh - h - 1.),
        w,
        h,
    ])
}

fn terrain(name: &str, solid: bool, x: i32, y: i32) -> Color {
    // The tint stays fixed to a ground cell when the player moves or zooms.
    let fleck = ((x as u32).wrapping_mul(239) ^ (y as u32).wrapping_mul(463)) % 9;
    match name.split('_').next().unwrap_or("") {
        "water" if name.starts_with("water_walk") => [0.59, 0.32, 0.116, 1.0],
        "water" | "river" if fleck <= 1 => [0.18, 0.66, 0.61, 1.0],
        "water" | "river" | "pond" => [0.048, 0.449, 0.479, 1.0],
        "stone" | "paving" | "path" => [0.855, 0.701, 0.434, 1.0],
        "dirt" | "sand" => [0.745, 0.479, 0.195, 1.0],
        "soil" => [0.373, 0.167, 0.077, 1.0],
        "cave" if name.contains("floor") => [0.103, 0.158, 0.243, 1.0],
        "cave" => [0.031, 0.038, 0.075, 1.0],
        "wood" | "floor" => [0.595, 0.319, 0.133, 1.0],
        "door" => [0.767, 0.176, 0.074, 1.0],
        _ if solid => [0.204, 0.108, 0.066, 1.0],
        _ if fleck == 0 => [0.215, 0.38, 0.087, 1.0],
        _ if fleck == 1 => [0.381, 0.569, 0.147, 1.0],
        _ => [0.306, 0.49, 0.117, 1.0],
    }
}

struct Chart<'a> {
    polys: &'a mut Vec<Polygon2d>,
    rect: [f32; 4],
    world: [f32; 4],
    unit: f32,
}

impl Chart<'_> {
    fn project(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let [x0, y0, x1, y1] = self.world;
        let [l, t, w, h] = self.rect;
        [
            l + w * ((x - x0) / (x1 - x0)).clamp(0., 1.),
            t + h * ((y - y0) / (y1 - y0)).clamp(0., 1.),
        ]
    }

    fn block(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        // Round shared edges once instead of rounding widths independently.
        let [l, t, width, height] = self.rect;
        let r = (x + w).min(l + width).round();
        let b = (y + h).min(t + height).round();
        let x = x.max(l).round();
        let y = y.max(t).round();
        if x >= r || y >= b {
            return;
        }
        self.polys.push(Polygon2d {
            points: vec![[x, y], [r, y], [r, b], [x, b]],
            fill_color: color,
            outline_color: [0.; 4],
            outline_width: 0.,
        });
    }

    fn frame(&mut self) {
        let [x, y, w, h] = self.rect;
        let u = self.unit;
        for (inset, color) in [(0., INK), (1., BRASS), (2., JADE), (5., INK)] {
            let i = inset * u;
            self.block(x + i, y + i, w - 2. * i, h - 2. * i, color);
        }
        for dx in [0., 1.] {
            for dy in [0., 1.] {
                let px = x + dx * (w - 7. * u);
                let py = y + dy * (h - 7. * u);
                self.block(px + u, py + u, 5. * u, 5. * u, BRASS);
                self.block(px + 2. * u, py + 2. * u, 3. * u, 3. * u, CREAM);
                self.block(px + 3. * u, py + 3. * u, u, u, INK);
            }
        }
        let p = 6. * u;
        self.rect = [x + p, y + p, w - 2. * p, h - 2. * p];
    }

    fn ground(&mut self, map: &TileMapV2, season: Option<Season>) {
        let [x0, y0, x1, y1] = self.world;
        let [l, t, w, h] = self.rect;
        let grid = map.projection();
        let nx = ((x1 - x0) / grid.tile_w).ceil().clamp(1., 64.) as i32;
        let ny = ((y1 - y0) / grid.tile_h).ceil().clamp(1., 44.) as i32;
        let mut layers: Vec<_> = map
            .layers()
            .iter()
            .enumerate()
            .filter(|(_, layer)| layer.visible && layer.pass == LayerPass::Ground)
            .map(|(i, layer)| (layer.order, i))
            .collect();
        layers.sort_unstable();
        let sample = |u: f32, v: f32| {
            let [x, y] = map.world_to_cell(x0 + u * (x1 - x0), y0 + v * (y1 - y0), 0.);
            layers
                .iter()
                .rev()
                .find_map(|&(_, i)| {
                    let cell = map.get_tile(i, x, y)?;
                    let tile = map.tileset().tile(cell.tile_id)?;
                    let color = terrain(&tile.name, tile.solid, x, y);
                    if tile.name.starts_with("grass") || tile.name.starts_with("meadow") {
                        let v = color[1];
                        return Some(match season {
                            Some(Season::Summer) => [0.12, v * 0.83, 0.11, 1.],
                            Some(Season::Autumn) => [v * 1.21, v * 0.8, 0.074, 1.],
                            Some(Season::Winter) => [v + 0.13, v + 0.24, v + 0.29, 1.],
                            _ => color,
                        });
                    }
                    Some(color)
                })
                .unwrap_or(JADE)
        };
        // Bound work independently of world size and coalesce horizontal runs.
        let cw = w / nx as f32;
        let ch = h / ny as f32;
        for row in 0..ny {
            let v = (row as f32 + 0.5) / ny as f32;
            let mut start = 0;
            let mut color = sample(0.5 / nx as f32, v);
            for col in 1..=nx {
                let next = if col == nx {
                    color
                } else {
                    sample((col as f32 + 0.5) / nx as f32, v)
                };
                if next != color || col == nx {
                    self.block(
                        l + start as f32 * cw,
                        t + row as f32 * ch,
                        (col - start) as f32 * cw,
                        ch,
                        color,
                    );
                    color = next;
                    start = col;
                }
            }
        }
    }

    fn pin(&mut self, pos: [f32; 2], size: f32, color: Color) {
        let [l, t, w, h] = self.rect;
        let [x, y] = self.project(pos);
        let u = self.unit;
        let r = (size * u).min(w * 0.5).min(h * 0.5);
        let x = x.clamp(l + r, (l + w - r).max(l + r));
        let y = y.clamp(t + r, (t + h - r).max(t + r));
        for (radius, tint) in [(r, INK), (r - u, color)] {
            self.polys.push(Polygon2d {
                points: vec![
                    [x, y - radius],
                    [x + radius, y],
                    [x, y + radius],
                    [x - radius, y],
                ],
                fill_color: tint,
                outline_color: [0.; 4],
                outline_width: 0.,
            });
        }
    }

    fn landmark(&mut self, p: &PropDoc, indoor: bool) {
        let [x, y] = self.project(p.world_pos);
        let u = self.unit;
        let id = p.id.as_str();
        if id.contains("bridge") {
            let w = p.size[0] / (self.world[2] - self.world[0]) * self.rect[2];
            self.block(x - w / 2., y - 2. * u, w, 5. * u, INK);
            self.block(x - w / 2., y - u, w, 3. * u, BRASS);
        } else if ["tree", "pine", "bamboo", "peach", "willow", "bush"]
            .iter()
            .any(|&k| id.contains(k))
        {
            let pink = id.contains("peach");
            let c = if pink {
                [0.85, 0.21, 0.21, 1.]
            } else {
                [0.044, 0.25, 0.092, 1.]
            };
            let top = if pink {
                [1., 0.5, 0.4, 1.]
            } else {
                [0.161, 0.467, 0.119, 1.]
            };
            self.block(x - 3. * u, y - u, 6. * u, 4. * u, JADE);
            self.block(x - 3. * u, y - 2. * u, 6. * u, 3. * u, c);
            self.block(x - 2. * u, y - 3. * u, 4. * u, 2. * u, top);
        } else if p.size[0] >= 4.0 || id.contains("stall") {
            self.block(x - 5. * u, y - 3. * u, 10. * u, 8. * u, INK);
            self.block(x - 4. * u, y + u, 8. * u, 3. * u, CREAM);
            self.block(x - u, y + 2. * u, 2. * u, 3. * u, INK);
            self.block(x - 6. * u, y - u, 12. * u, 2. * u, INK);
            self.block(x - 5. * u, y - 2. * u, 10. * u, 2. * u, CORAL);
            self.block(x - 4. * u, y - 3. * u, 8. * u, 2. * u, CORAL);
            self.block(x - 3. * u, y - 4. * u, 6. * u, u, BRASS);
        } else if indoor || id.contains("well") || id.contains("chest") {
            self.block(x - 3. * u, y - u, 6. * u, 4. * u, INK);
            self.block(x - 2. * u, y - 2. * u, 4. * u, 3. * u, BRASS);
            self.block(x - 2. * u, y - 2. * u, 4. * u, u, CREAM);
        }
    }
}

impl Window2dSession {
    pub(super) fn illustrated_minimap(
        &self,
        cfg: &Minimap2dConfig,
        stretch: StretchViewportResult,
        polys: &mut Vec<Polygon2d>,
    ) -> (bool, usize) {
        let Some(rect) = anchor(cfg, stretch) else {
            return (false, 0);
        };
        let zone = self.zone_docs.get(&self.current_map);
        let world = zone
            .and_then(|z| z.camera_bounds)
            .filter(|b| b[2] > b[0] && b[3] > b[1])
            .unwrap_or_else(|| {
                let ([x0, y0], [x1, y1]) = find_occupied_bounds(&self.map);
                let g = self.map.projection();
                let [x, y] = self.map.cell_to_world(x0, y0, 0.);
                let [r, b] = self.map.cell_to_world(x1.max(x0), y1.max(y0), 0.);
                [
                    x.min(r) - g.tile_w * 0.5,
                    y.min(b) - g.tile_h * 0.5,
                    x.max(r) + g.tile_w * 0.5,
                    y.max(b) + g.tile_h * 0.5,
                ]
            });
        let unit = stretch.scale[0]
            .min(stretch.scale[1])
            .max(0.8)
            .min(rect[2] / 42.)
            .min(rect[3] / 32.);
        let mut chart = Chart {
            polys,
            rect,
            world,
            unit,
        };
        chart.frame();
        chart.ground(&self.map, self.tile_skin().map(|_| self.clock.season));
        let [x, y] = chart.project([self.cam.left, self.cam.top]);
        let [r, b] = chart.project([
            self.cam.left + self.cam.width,
            self.cam.top + self.cam.height,
        ]);
        if x < r && y < b {
            chart.polys.push(Polygon2d {
                points: vec![[x, y], [r, y], [r, b], [x, b]],
                fill_color: [1., 0.91, 0.63, 0.09],
                outline_color: [1., 0.955, 0.75, 0.83],
                outline_width: unit,
            });
        }
        let indoor = zone.is_some_and(|z| z.indoor);
        for p in self
            .props
            .iter()
            .filter(|p| {
                p.world_pos[0] >= world[0]
                    && p.world_pos[0] < world[2]
                    && p.world_pos[1] >= world[1]
                    && p.world_pos[1] < world[3]
            })
            .take(256)
        {
            chart.landmark(p, indoor);
        }
        if cfg.show_plots {
            for plot in self
                .farm_plots
                .iter()
                .filter(|p| p.zone == self.current_map)
            {
                let [x, y] = chart.project(self.map.cell_to_world(plot.tx, plot.ty, 0.));
                let c = if plot.crop_id.is_some() {
                    [0.25, 0.60, 0.063, 1.]
                } else {
                    [0.395, 0.178, 0.076, 1.]
                };
                chart.block(x - 1.5 * unit, y - 1.5 * unit, 3. * unit, 3. * unit, c);
            }
        }
        if cfg.show_nodes {
            for id in self.scene_tree.iter_preorder() {
                if let Some(node) = self.scene_tree.get(id) {
                    if node.world_visible
                        && !node.queued_for_free
                        && matches!(node.kind, NodeKind2D::Sprite2D { .. })
                    {
                        chart.pin(node.world.position, 2.5, BRASS);
                    }
                }
            }
        }
        if cfg.show_npcs {
            for npc in self.npcs.iter().filter(|n| n.map_id == self.current_map) {
                chart.pin(npc.pos, 3.5, SKY);
            }
        }
        if cfg.show_enemies {
            for e in self.enemies.iter().filter(|e| {
                e.alive && e.doc.zone == self.current_map && e.doc.floor == self.mine_floor
            }) {
                chart.pin(e.pos, 3.5, CORAL);
            }
        }
        let mut waypoints = 0;
        for (_, pos) in self
            .quest_dag_tracker
            .active_waypoints(&self.quest_dag_defs, &self.current_map)
        {
            chart.pin(pos, 4.5, CREAM);
            waypoints += 1;
        }
        if let Some(pos) = self.active_player_pos() {
            chart.pin(pos, 6., [1.0, 0.96, 0.79, 1.]);
            chart.pin(pos, 3.7, CORAL);
        }
        (true, waypoints)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn illustrated_anchor_follows_letterboxing_and_is_optional() {
        let cfg: Minimap2dConfig = serde_json::from_str("{}").unwrap();
        assert!(!cfg.illustrated);
        let cfg: Minimap2dConfig =
            serde_json::from_str(r#"{"illustrated":true,"anchor_px":[1100,14,166,112]}"#).unwrap();
        assert!(cfg.illustrated);
        let stretch = |size| {
            compute_stretch_viewport(
                [1280, 720],
                size,
                StretchMode2d::CanvasItems,
                StretchAspect2d::Keep,
            )
        };
        assert_eq!(
            anchor(&cfg, stretch([1600, 720])),
            Some([1260., 14., 166., 112.])
        );
        assert_eq!(
            anchor(&cfg, stretch([1920, 1080])),
            Some([1650., 21., 249., 168.])
        );
        assert!(anchor(&cfg, stretch([30, 20])).is_none());
    }

    #[test]
    fn map_detail_is_clipped_and_walkable_crossings_stand_out() {
        let mut polys = Vec::new();
        let mut chart = Chart {
            polys: &mut polys,
            rect: [10., 20., 160., 100.],
            world: [-2., -1., 6., 7.],
            unit: 1.,
        };
        chart.frame();
        assert_eq!(chart.project([2., 3.]), [90., 70.]);
        chart.pin([90., 70.], 6., CREAM);
        assert!(polys
            .iter()
            .flat_map(|p| &p.points)
            .all(|p| (10.0..=170.).contains(&p[0]) && (20.0..=120.).contains(&p[1])));
        assert_ne!(
            terrain("water_walk_b1", false, 0, 0),
            terrain("water_f0_b1", true, 0, 0)
        );
    }
}
