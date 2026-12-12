//! Unified 2D Game Window session (`age.game2d/1`) integrating TileMapV2,
//! AutoBump collision calibration, greedy solid-tile merging, 2.5D elevation
//! jump/bounce physics, and `rapier2d` sliding & sensor triggers.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use agp::assets::{decode_png_bytes, ImageData};
use agp::physics2d::{
    project_shadow_scale, BodyId2d, BodyKind2d, BodySpec2d, ColliderShape2d, ElevationState,
    PhysicsWorld2d,
};
use agp::render2d::autobump::{
    autobump_rect, merge_solid_cells, AutoBumpConfig, AutoBumpMode, BumpShape,
};
use agp::render2d::tilemap_v2::{
    v2_chunk_of, TileMapV2, TileMapV2Camera, TileMapV2Entity, TileMapV2Renderer,
    DEFAULT_TILEMAP_V2_CAPACITY, V2_CHUNK_EDGE,
};
use agp::render2d::tileset::{is_safe_relative, resolve_safe_relative};
use agp::renderer::{
    capture::{capture_png, sha256_hex},
    target::OffscreenTarget,
    GpuDevice,
};
use iced_wgpu::wgpu;
use serde::{Deserialize, Serialize};

use crate::tilemap_v2::{CameraDoc, CaptureRecord};

pub const GAME2D_SCHEMA: &str = "age.game2d/1";

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerDoc {
    pub atlas: String,
    pub rect: [u32; 4],
    pub spawn: [f32; 2],
    pub size: [f32; 2],
    pub radius: f32,
    pub speed: f32,
    pub jump_impulse: f32,
    #[serde(default)]
    pub shadow_atlas: Option<String>,
    #[serde(default)]
    pub shadow_rect: Option<[u32; 4]>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropDoc {
    pub id: String,
    pub atlas: String,
    pub rect: [u32; 4],
    pub world_pos: [f32; 2],
    pub size: [f32; 2],
    pub foot_y: f32,
    #[serde(default)]
    pub autobump: Option<String>,
    #[serde(default)]
    pub foot_ratio: Option<f32>,
    #[serde(default)]
    pub collider_height: Option<f32>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriggerDoc {
    pub id: String,
    pub min: [f32; 2],
    pub max: [f32; 2],
    #[serde(default)]
    pub base_elevation: f32,
    #[serde(default)]
    pub height: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DropDoc {
    pub id: String,
    pub atlas: String,
    pub rect: [u32; 4],
    pub world_pos: [f32; 2],
    pub size: [f32; 2],
    #[serde(default)]
    pub initial_vz: f32,
    #[serde(default = "default_restitution")]
    pub restitution: f32,
}

fn default_restitution() -> f32 {
    0.55
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Game2dProjectDoc {
    pub schema: String,
    pub title: String,
    pub tilemap: String,
    pub camera: CameraDoc,
    #[serde(default)]
    pub viewport: Option<[u32; 2]>,
    pub player: PlayerDoc,
    #[serde(default)]
    pub props: Vec<PropDoc>,
    #[serde(default)]
    pub triggers: Vec<TriggerDoc>,
    #[serde(default)]
    pub drops: Vec<DropDoc>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Game2dAction {
    Move {
        dx: f32,
        dy: f32,
        steps: u32,
        #[serde(default = "default_dt")]
        dt: f32,
    },
    Jump {
        #[serde(default)]
        impulse: Option<f32>,
    },
    Step {
        steps: u32,
        #[serde(default = "default_dt")]
        dt: f32,
    },
    Raycast {
        origin: [f32; 2],
        dir: [f32; 2],
        max_toi: f32,
    },
    Capture {
        label: String,
    },
}

fn default_dt() -> f32 {
    1.0 / 60.0
}

#[derive(Clone, Debug, Serialize)]
pub struct RaycastHitRecord {
    pub tag: String,
    pub point: [f32; 2],
    pub toi: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Game2dReport {
    pub title: String,
    pub raw_solid_tiles: usize,
    pub merged_collider_count: usize,
    pub autobump_footprints: BTreeMap<String, [f32; 2]>,
    pub player_pos: [f32; 2],
    pub player_z: f32,
    pub peak_player_z: f32,
    pub triggered_sensors: Vec<String>,
    pub raycast_hits: Vec<Option<RaycastHitRecord>>,
    pub captures: Vec<CaptureRecord>,
}

struct DropRuntime {
    atlas: String,
    rect: [u32; 4],
    world_pos: [f32; 2],
    size: [f32; 2],
    elev: ElevationState,
}

pub struct Window2dSession {
    pub root: PathBuf,
    pub title: String,
    pub map: TileMapV2,
    pub cam: TileMapV2Camera,
    pub viewport: [u32; 2],
    pub physics: PhysicsWorld2d,
    pub player_body: BodyId2d,
    pub player_elev: ElevationState,
    pub player_doc: PlayerDoc,
    pub peak_player_z: f32,
    pub elapsed_sec: f32,
    pub raw_solid_tiles: usize,
    pub merged_collider_count: usize,
    pub autobump_footprints: BTreeMap<String, [f32; 2]>,
    props: Vec<PropDoc>,
    drops: Vec<DropRuntime>,
    sensor_names: BTreeMap<BodyId2d, String>,
    triggered_sensors: BTreeSet<String>,
    raycast_hits: Vec<Option<RaycastHitRecord>>,
    renderer: Option<TileMapV2Renderer>,
}

impl Window2dSession {
    pub fn load(project_dir: &Path) -> Result<Self, String> {
        let project_path = project_dir.join("project.json");
        let bytes = fs::read(&project_path)
            .map_err(|e| format!("game2d.project: {}: {e}", project_path.display()))?;
        let doc: Game2dProjectDoc =
            serde_json::from_slice(&bytes).map_err(|e| format!("game2d.project: {e}"))?;
        if doc.schema != GAME2D_SCHEMA {
            return Err(format!(
                "game2d.schema: expected {GAME2D_SCHEMA}, got {}",
                doc.schema
            ));
        }
        if !is_safe_relative(&doc.tilemap) {
            return Err(format!("game2d.path: unsafe tilemap path {:?}", doc.tilemap));
        }

        let map = TileMapV2::load(project_dir, &doc.tilemap)?;
        let mut atlas_images: BTreeMap<String, ImageData> = BTreeMap::new();
        for atlas in map.tileset().atlases() {
            let p = resolve_safe_relative(project_dir, &atlas.path)?;
            let raw = fs::read(&p).map_err(|e| format!("game2d.atlas {}: {e}", p.display()))?;
            let sha = sha256_hex(&raw);
            if let Some(exp) = &atlas.sha256 {
                if &sha != exp {
                    return Err(format!("game2d.atlas sha256 mismatch for {}", atlas.id));
                }
            }
            let img = decode_png_bytes(&raw, &sha)?;
            atlas_images.insert(atlas.id.clone(), img);
        }

        let mut physics = PhysicsWorld2d::new([0.0, 0.0]);
        let player_body = physics.add_body(BodySpec2d {
            kind: BodyKind2d::Kinematic,
            pos: doc.player.spawn,
            shape: ColliderShape2d::Circle {
                radius: doc.player.radius,
            },
            is_sensor: false,
            base_elevation: 0.0,
            height: 1.0,
            tag: "player".into(),
        })?;

        // Merge solid tile cells per (layer_elevation, collider_height) group.
        let mut groups: BTreeMap<(i32, i32), Vec<[i32; 2]>> = BTreeMap::new();
        let mut raw_solid_tiles = 0usize;
        let ([min_cx, min_cy], [max_cx, max_cy]) = find_occupied_bounds(&map);
        for (layer_idx, layer) in map.layers().iter().enumerate() {
            for cy in min_cy..=max_cy {
                for cx in min_cx..=max_cx {
                    if let Some(cell) = map.get_tile(layer_idx, cx, cy) {
                        if let Some(def) = map.tileset().tile(cell.tile_id) {
                            if def.solid {
                                raw_solid_tiles += 1;
                                let h_milli = (def.collider_height * 1000.0).round() as i32;
                                let elev = i32::from(layer.elevation) + i32::from(def.elevation);
                                groups.entry((elev, h_milli)).or_default().push([cx, cy]);
                            }
                        }
                    }
                }
            }
        }
        let mut merged_collider_count = 0usize;
        let proj = map.projection();
        for ((elev, h_milli), cells) in groups {
            let rects = merge_solid_cells(&cells);
            merged_collider_count += rects.len();
            physics.add_merged_tile_colliders(
                &rects,
                proj.tile_w,
                proj.tile_h,
                elev as f32,
                h_milli as f32 / 1000.0,
                "tile_solid",
            )?;
        }

        // AutoBump props.
        let mut autobump_footprints = BTreeMap::new();
        for prop in &doc.props {
            if let Some(mode_str) = prop.autobump.as_deref() {
                let img = atlas_images
                    .get(&prop.atlas)
                    .ok_or_else(|| format!("game2d.prop: unknown atlas {:?}", prop.atlas))?;
                let cfg = match mode_str {
                    "footprint" => AutoBumpConfig {
                        mode: AutoBumpMode::TopDownFootprint {
                            foot_ratio: prop.foot_ratio.unwrap_or(0.30),
                        },
                        alpha_threshold: 16,
                        padding_px: 0.0,
                    },
                    "silhouette" => AutoBumpConfig::silhouette_default(),
                    other => return Err(format!("game2d.prop: unknown autobump mode {other:?}")),
                };
                let res = autobump_rect(img, prop.rect, &cfg)?;
                if let BumpShape::Aabb { min, max } = &res.shape {
                    autobump_footprints.insert(
                        prop.id.clone(),
                        [max[0] - min[0], max[1] - min[1]],
                    );
                }
                physics.add_autobump_body(
                    prop.world_pos,
                    prop.size,
                    &res.shape,
                    0.0,
                    prop.collider_height.unwrap_or(0.0),
                    &prop.id,
                )?;
            }
        }

        // Sensors.
        let mut sensor_names = BTreeMap::new();
        for trig in &doc.triggers {
            let hw = ((trig.max[0] - trig.min[0]).abs() * 0.5).max(0.05);
            let hh = ((trig.max[1] - trig.min[1]).abs() * 0.5).max(0.05);
            let cx = (trig.min[0] + trig.max[0]) * 0.5;
            let cy = (trig.min[1] + trig.max[1]) * 0.5;
            let sid = physics.add_body(BodySpec2d {
                kind: BodyKind2d::Static,
                pos: [cx, cy],
                shape: ColliderShape2d::Box {
                    half_extents: [hw, hh],
                },
                is_sensor: true,
                base_elevation: trig.base_elevation,
                height: trig.height,
                tag: trig.id.clone(),
            })?;
            sensor_names.insert(sid, trig.id.clone());
        }

        let drops = doc
            .drops
            .iter()
            .map(|d| {
                let mut elev = ElevationState::new(0.0).with_restitution(d.restitution);
                if d.initial_vz > 0.0 {
                    elev.vz = d.initial_vz;
                    elev.grounded = false;
                }
                DropRuntime {
                    atlas: d.atlas.clone(),
                    rect: d.rect,
                    world_pos: d.world_pos,
                    size: d.size,
                    elev,
                }
            })
            .collect();

        let clear = doc.camera.clear_color.unwrap_or([0.08, 0.1, 0.12, 1.0]);
        let cam = TileMapV2Camera {
            left: doc.camera.left,
            top: doc.camera.top,
            width: doc.camera.width,
            height: doc.camera.height,
            clear_color: wgpu::Color {
                r: clear[0],
                g: clear[1],
                b: clear[2],
                a: clear[3],
            },
        };
        let viewport = doc.viewport.unwrap_or([640, 360]);

        Ok(Self {
            root: project_dir.to_path_buf(),
            title: doc.title,
            map,
            cam,
            viewport,
            physics,
            player_body,
            player_elev: ElevationState::new(0.0),
            player_doc: doc.player,
            peak_player_z: 0.0,
            elapsed_sec: 0.0,
            raw_solid_tiles,
            merged_collider_count,
            autobump_footprints,
            props: doc.props,
            drops,
            sensor_names,
            triggered_sensors: BTreeSet::new(),
            raycast_hits: Vec::new(),
            renderer: None,
        })
    }

    pub fn jump(&mut self, impulse: Option<f32>) -> bool {
        self.player_elev
            .jump(impulse.unwrap_or(self.player_doc.jump_impulse))
    }

    pub fn step_player(&mut self, input_dx: f32, input_dy: f32, dt: f32) -> Result<(), String> {
        self.elapsed_sec += dt;
        self.player_elev.step(dt, 0.0);
        self.peak_player_z = self.peak_player_z.max(self.player_elev.z);

        let len2 = input_dx * input_dx + input_dy * input_dy;
        let (ndx, ndy) = if len2 > 1e-6 {
            let inv = 1.0 / len2.sqrt();
            (input_dx * inv, input_dy * inv)
        } else {
            (0.0, 0.0)
        };
        let desired = [
            ndx * self.player_doc.speed * dt,
            ndy * self.player_doc.speed * dt,
        ];
        let mv = self
            .physics
            .move_character_2d(self.player_body, desired, self.player_elev.z, dt)?;
        for sid in mv.overlapping_sensors {
            if let Some(name) = self.sensor_names.get(&sid) {
                self.triggered_sensors.insert(name.clone());
            }
        }
        for drop in &mut self.drops {
            drop.elev.step(dt, 0.0);
        }
        Ok(())
    }

    fn build_entities(&self) -> Vec<TileMapV2Entity> {
        let mut ents = Vec::new();
        let elev_scale = self.map.projection().elev_scale;
        for prop in &self.props {
            ents.push(TileMapV2Entity {
                atlas: prop.atlas.clone(),
                rect: prop.rect,
                world_pos: prop.world_pos,
                size: prop.size,
                foot_y: prop.foot_y,
                flip_x: false,
                color: [1.0; 4],
            });
        }
        if let Some(ppos) = self.physics.body_pos(self.player_body) {
            if let (Some(sa), Some(sr)) = (
                self.player_doc.shadow_atlas.as_ref(),
                self.player_doc.shadow_rect,
            ) {
                let (s_scale, s_alpha) = project_shadow_scale(self.player_elev.z, 0.0);
                ents.push(TileMapV2Entity {
                    atlas: sa.clone(),
                    rect: sr,
                    world_pos: [ppos[0], ppos[1] - 0.04],
                    size: [
                        self.player_doc.size[0] * 0.75 * s_scale,
                        self.player_doc.size[1] * 0.35 * s_scale,
                    ],
                    foot_y: ppos[1] - 0.05,
                    flip_x: false,
                    color: [1.0, 1.0, 1.0, 0.72 * s_alpha],
                });
            }
            ents.push(TileMapV2Entity {
                atlas: self.player_doc.atlas.clone(),
                rect: self.player_doc.rect,
                world_pos: [
                    ppos[0],
                    ppos[1] - self.player_doc.size[1] * 0.45 - self.player_elev.z * elev_scale,
                ],
                size: self.player_doc.size,
                foot_y: ppos[1],
                flip_x: false,
                color: [1.0; 4],
            });
        }
        for drop in &self.drops {
            ents.push(TileMapV2Entity {
                atlas: drop.atlas.clone(),
                rect: drop.rect,
                world_pos: [
                    drop.world_pos[0],
                    drop.world_pos[1] - drop.elev.z * elev_scale,
                ],
                size: drop.size,
                foot_y: drop.world_pos[1],
                flip_x: false,
                color: [1.0; 4],
            });
        }
        ents
    }

    pub fn render_to_view(
        &mut self,
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
        view: &wgpu::TextureView,
    ) -> Result<(u64, usize), String> {
        let ents = self.build_entities();
        let mut renderer = self.renderer.take().map(Ok).unwrap_or_else(|| {
            let mut r = TileMapV2Renderer::new(gpu, format, DEFAULT_TILEMAP_V2_CAPACITY)?;
            r.register_tileset_atlases(gpu, &self.root, self.map.tileset())?;
            Ok::<TileMapV2Renderer, String>(r)
        })?;
        let before = renderer.rebuilt_chunks;
        let res = renderer.sync_and_render(
            gpu,
            view,
            &mut self.map,
            &self.cam,
            self.elapsed_sec,
            &ents,
        );
        let delta = renderer.rebuilt_chunks - before;
        let drawn = renderer.total_quads_drawn;
        self.renderer = Some(renderer);
        res?;
        Ok((delta, drawn))
    }

    pub fn run_script(
        &mut self,
        gpu: &GpuDevice,
        actions: &[Game2dAction],
        out_dir: &Path,
    ) -> Result<Game2dReport, String> {
        fs::create_dir_all(out_dir)
            .map_err(|e| format!("game2d.out: {}: {e}", out_dir.display()))?;
        let target = OffscreenTarget::new(gpu, self.viewport[0], self.viewport[1])
            .map_err(|e| format!("OffscreenTarget: {e}"))?;
        let mut captures = Vec::new();

        for action in actions {
            match action {
                Game2dAction::Move { dx, dy, steps, dt } => {
                    for _ in 0..*steps {
                        self.step_player(*dx, *dy, *dt)?;
                    }
                }
                Game2dAction::Jump { impulse } => {
                    self.jump(*impulse);
                }
                Game2dAction::Step { steps, dt } => {
                    for _ in 0..*steps {
                        self.step_player(0.0, 0.0, *dt)?;
                    }
                }
                Game2dAction::Raycast {
                    origin,
                    dir,
                    max_toi,
                } => {
                    let hit = self.physics.raycast(
                        *origin,
                        *dir,
                        *max_toi,
                        self.player_elev.z,
                        Some(self.player_body),
                    );
                    let rec = hit.map(|h| RaycastHitRecord {
                        tag: self.physics.body_tag(h.body_id).unwrap_or("").to_string(),
                        point: h.point,
                        toi: h.toi,
                    });
                    self.raycast_hits.push(rec);
                }
                Game2dAction::Capture { label } => {
                    if !is_safe_relative(&format!("{label}.png")) {
                        return Err(format!("game2d.capture: unsafe label {label:?}"));
                    }
                    let (delta, drawn) =
                        self.render_to_view(gpu, target.format, target.view())?;
                    let (png, _) = capture_png(gpu, &target)
                        .map_err(|e| format!("capture_png: {e}"))?;
                    let sha = sha256_hex(&png);
                    let png_path = resolve_safe_relative(out_dir, &format!("{label}.png"))?;
                    fs::write(&png_path, &png)
                        .map_err(|e| format!("write {}: {e}", png_path.display()))?;
                    captures.push(CaptureRecord {
                        label: label.clone(),
                        path: png_path.to_string_lossy().into_owned(),
                        sha256: sha,
                        rebuilt_chunks_delta: delta,
                        total_quads_drawn: drawn,
                    });
                }
            }
        }

        let player_pos = self.physics.body_pos(self.player_body).unwrap_or([0.0, 0.0]);
        Ok(Game2dReport {
            title: self.title.clone(),
            raw_solid_tiles: self.raw_solid_tiles,
            merged_collider_count: self.merged_collider_count,
            autobump_footprints: self.autobump_footprints.clone(),
            player_pos,
            player_z: self.player_elev.z,
            peak_player_z: self.peak_player_z,
            triggered_sensors: self.triggered_sensors.iter().cloned().collect(),
            raycast_hits: self.raycast_hits.clone(),
            captures,
        })
    }
}

fn find_occupied_bounds(map: &TileMapV2) -> ([i32; 2], [i32; 2]) {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    // Sample conservatively using camera/origin scan across sparse chunks up to [-64..128]
    for cy in -64..128 {
        for cx in -64..128 {
            let mut any = false;
            for l in 0..map.layers().len() {
                if map.get_tile(l, cx, cy).is_some() {
                    any = true;
                    break;
                }
            }
            if any {
                let _ = v2_chunk_of([cx, cy]);
                let _ = V2_CHUNK_EDGE;
                min_x = min_x.min(cx);
                min_y = min_y.min(cy);
                max_x = max_x.max(cx);
                max_y = max_y.max(cy);
            }
        }
    }
    if min_x == i32::MAX {
        ([0, 0], [-1, -1])
    } else {
        ([min_x, min_y], [max_x, max_y])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn window2d_loads_merges_colliders_and_jumps_fence() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p.copy_from_slice(&[80, 160, 80, 255]);
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();

        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [
                    {"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16]},
                    {"id": 2, "name": "fence", "atlas": "a", "rect": [16, 0, 16, 16], "solid": true, "collider_height": 0.5}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let mut cells = Vec::new();
        for y in 0..5 {
            cells.push(serde_json::json!({"x": 3, "y": y, "tile_id": 2}));
        }
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ysort", "pass": "y_sort", "cells": cells}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/1",
                "title": "win2d_test",
                "tilemap": "map.json",
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 5.0},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.5, 2.5], "size": [1.0, 1.0], "radius": 0.3, "speed": 5.0, "jump_impulse": 9.5},
                "triggers": [{"id": "east_zone", "min": [4.2, 1.5], "max": [5.5, 3.5], "base_elevation": 0.0, "height": 2.0}]
            }))
            .unwrap(),
        )
        .unwrap();

        let mut session = Window2dSession::load(&dir).unwrap();
        assert_eq!(session.raw_solid_tiles, 5);
        assert_eq!(session.merged_collider_count, 1);

        session.jump(None);
        for _ in 0..36 {
            session.step_player(1.0, 0.0, 1.0 / 60.0).unwrap();
        }
        assert!(session.triggered_sensors.contains("east_zone"));
        let _ = fs::remove_dir_all(&dir);
    }
}
