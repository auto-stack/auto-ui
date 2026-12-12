//! W3-1 Clustered point lighting (`16x8x8` clusters, up to 256 dynamic point lights)
//! (`age3d.large-scene-perf.v1`).

use glam::{Mat4, Vec3, Vec4};

use super::culling::rand01;
use super::lighting_env::{LightingEnvError, PointLightDef};

pub const MAX_CLUSTERED_POINT_LIGHTS: usize = 256;
pub const CLUSTER_TILES_X: u32 = 16;
pub const CLUSTER_TILES_Y: u32 = 8;
pub const CLUSTER_SLICES_Z: u32 = 8;
pub const CLUSTER_COUNT: usize =
    (CLUSTER_TILES_X * CLUSTER_TILES_Y * CLUSTER_SLICES_Z) as usize;
pub const MAX_LIGHTS_PER_CLUSTER: usize = 32;
const HEADER_WORDS: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct ClusteredLightsSpec {
    pub count: u32,
    pub radius: f32,
    pub energy: f32,
    pub decay: f32,
    pub spread_x: f32,
    pub spread_y: f32,
    pub spread_z: f32,
    pub height_min: f32,
    pub height_max: f32,
    pub orbit_speed: f32,
    pub seed: i32,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct ClusteredLightsStats {
    pub total_lights: usize,
    pub active_clusters: usize,
    pub max_lights_per_cluster: usize,
    pub total_light_refs: usize,
}

#[derive(Clone, Debug)]
pub struct ClusteredLightGrid {
    pub lights_bytes: Vec<u8>,
    pub grid_words: Vec<u32>,
    pub stats: ClusteredLightsStats,
}

impl ClusteredLightsSpec {
    pub fn generate_lights(&self, time: f32) -> Result<Vec<PointLightDef>, LightingEnvError> {
        if self.count == 0 || self.count as usize > MAX_CLUSTERED_POINT_LIGHTS {
            return Err(LightingEnvError::Budget(
                "clusteredLights3d count must be in [1, 256]",
            ));
        }
        let palette = [
            [1.0, 0.35, 0.25],
            [0.25, 0.85, 1.0],
            [1.0, 0.82, 0.28],
            [0.45, 1.0, 0.55],
            [0.92, 0.42, 1.0],
        ];
        let mut lights = Vec::with_capacity(self.count as usize);
        let h_span = (self.height_max - self.height_min).max(0.0);
        for i in 0..self.count {
            let bx = (rand01(self.seed, i * 5) - 0.5) * self.spread_x;
            let bz = (rand01(self.seed, i * 5 + 1) - 0.5) * self.spread_z;
            let y = self.height_min
                + rand01(self.seed, i * 5 + 2) * h_span * self.spread_y.max(0.1);
            let phase = rand01(self.seed, i * 5 + 3) * std::f32::consts::TAU;
            let orbit_r = 0.8 + 1.8 * rand01(self.seed, i * 5 + 4);
            let angle = phase + time * self.orbit_speed;
            let x = bx + angle.cos() * orbit_r;
            let z = bz + angle.sin() * orbit_r;
            let color = palette[(i as usize) % palette.len()];
            lights.push(PointLightDef::admit(
                [x, y, z],
                color,
                self.energy,
                self.radius,
                self.decay,
            )?);
        }
        Ok(lights)
    }
}

impl ClusteredLightGrid {
    pub fn empty() -> Self {
        let mut grid_words = vec![0u32; HEADER_WORDS + CLUSTER_COUNT * 2];
        grid_words[0] = CLUSTER_TILES_X;
        grid_words[1] = CLUSTER_TILES_Y;
        grid_words[2] = CLUSTER_SLICES_Z;
        grid_words[3] = 0;
        grid_words[4] = 1;
        grid_words[5] = 1;
        grid_words[6] = 0.0f32.to_bits();
        grid_words[7] = 200.0f32.to_bits();
        Self {
            lights_bytes: vec![0u8; 48],
            grid_words,
            stats: ClusteredLightsStats {
                total_lights: 0,
                active_clusters: 0,
                max_lights_per_cluster: 0,
                total_light_refs: 0,
            },
        }
    }

    pub fn build(
        lights: &[PointLightDef],
        vp: Mat4,
        eye_pos: Vec3,
        width: u32,
        height: u32,
        far: f32,
    ) -> Result<Self, LightingEnvError> {
        if lights.len() > MAX_CLUSTERED_POINT_LIGHTS {
            return Err(LightingEnvError::Budget(
                "clustered point lights exceed 256",
            ));
        }
        if lights.is_empty() {
            return Ok(Self::empty());
        }
        let width = width.max(1);
        let height = height.max(1);
        let far = far.max(1.0);

        let mut lights_bytes = Vec::with_capacity(lights.len() * 48);
        let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); CLUSTER_COUNT];

        for (light_idx, light) in lights.iter().enumerate() {
            for w in [
                light.position[0],
                light.position[1],
                light.position[2],
                light.distance,
                light.color[0],
                light.color[1],
                light.color[2],
                light.energy,
                light.decay,
                0.0,
                0.0,
                0.0,
            ] {
                lights_bytes.extend_from_slice(&w.to_le_bytes());
            }

            let center = Vec3::from_array(light.position);
            let r = if light.distance > 0.0 {
                light.distance
            } else {
                far
            };
            let d_eye = (center - eye_pos).length();
            let d_min = (d_eye - r).max(0.0);
            let d_max = (d_eye + r).min(far);
            if d_min > far {
                continue;
            }

            let sz0 = ((d_min / far) * CLUSTER_SLICES_Z as f32)
                .floor()
                .clamp(0.0, (CLUSTER_SLICES_Z - 1) as f32) as u32;
            let sz1 = ((d_max / far) * CLUSTER_SLICES_Z as f32)
                .floor()
                .clamp(0.0, (CLUSTER_SLICES_Z - 1) as f32) as u32;

            let (tx0, tx1, ty0, ty1) = project_light_tiles(center, r, vp, width, height);
            for sz in sz0..=sz1 {
                for ty in ty0..=ty1 {
                    for tx in tx0..=tx1 {
                        let cid = ((sz * CLUSTER_TILES_Y + ty) * CLUSTER_TILES_X + tx) as usize;
                        let cell = &mut buckets[cid];
                        if cell.len() < MAX_LIGHTS_PER_CLUSTER {
                            cell.push(light_idx as u32);
                        }
                    }
                }
            }
        }

        let base_list = HEADER_WORDS + CLUSTER_COUNT * 2;
        let mut grid_words = vec![0u32; base_list];
        grid_words[0] = CLUSTER_TILES_X;
        grid_words[1] = CLUSTER_TILES_Y;
        grid_words[2] = CLUSTER_SLICES_Z;
        grid_words[3] = lights.len() as u32;
        grid_words[4] = width;
        grid_words[5] = height;
        grid_words[6] = 0.0f32.to_bits();
        grid_words[7] = far.to_bits();

        let mut active_clusters = 0usize;
        let mut max_lights_per_cluster = 0usize;
        let mut total_light_refs = 0usize;
        for (cid, list) in buckets.iter().enumerate() {
            let offset = grid_words.len() as u32;
            let count = list.len() as u32;
            grid_words[HEADER_WORDS + cid * 2] = offset;
            grid_words[HEADER_WORDS + cid * 2 + 1] = count;
            if !list.is_empty() {
                active_clusters += 1;
                max_lights_per_cluster = max_lights_per_cluster.max(list.len());
                total_light_refs += list.len();
                grid_words.extend_from_slice(list);
            }
        }

        Ok(Self {
            lights_bytes,
            grid_words,
            stats: ClusteredLightsStats {
                total_lights: lights.len(),
                active_clusters,
                max_lights_per_cluster,
                total_light_refs,
            },
        })
    }
}

fn project_light_tiles(
    center: Vec3,
    radius: f32,
    vp: Mat4,
    width: u32,
    height: u32,
) -> (u32, u32, u32, u32) {
    let mut min_px = f32::INFINITY;
    let mut max_px = f32::NEG_INFINITY;
    let mut min_py = f32::INFINITY;
    let mut max_py = f32::NEG_INFINITY;
    let mut any_behind = false;

    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            for sz in [-1.0f32, 1.0] {
                let corner = center + Vec3::new(sx, sy, sz) * radius;
                let clip = vp * Vec4::new(corner.x, corner.y, corner.z, 1.0);
                if clip.w <= 1e-4 {
                    any_behind = true;
                    break;
                }
                let ndc_x = clip.x / clip.w;
                let ndc_y = clip.y / clip.w;
                let px = (ndc_x * 0.5 + 0.5) * width as f32;
                let py = (-ndc_y * 0.5 + 0.5) * height as f32;
                min_px = min_px.min(px);
                max_px = max_px.max(px);
                min_py = min_py.min(py);
                max_py = max_py.max(py);
            }
        }
    }
    if any_behind || !min_px.is_finite() {
        return (0, CLUSTER_TILES_X - 1, 0, CLUSTER_TILES_Y - 1);
    }
    let tx0 = ((min_px / width as f32) * CLUSTER_TILES_X as f32)
        .floor()
        .clamp(0.0, (CLUSTER_TILES_X - 1) as f32) as u32;
    let tx1 = ((max_px / width as f32) * CLUSTER_TILES_X as f32)
        .floor()
        .clamp(0.0, (CLUSTER_TILES_X - 1) as f32) as u32;
    let ty0 = ((min_py / height as f32) * CLUSTER_TILES_Y as f32)
        .floor()
        .clamp(0.0, (CLUSTER_TILES_Y - 1) as f32) as u32;
    let ty1 = ((max_py / height as f32) * CLUSTER_TILES_Y as f32)
        .floor()
        .clamp(0.0, (CLUSTER_TILES_Y - 1) as f32) as u32;
    (tx0.min(tx1), tx0.max(tx1), ty0.min(ty1), ty0.max(ty1))
}
