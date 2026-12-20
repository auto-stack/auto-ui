//! Map-local, editable outdoor rendering. The runtime and Studio both replay
//! the same ordered brush strokes. Only root placement is baked.
use super::*;
pub use agp::render2d::compositor2d::{FoliageSpecies2d, Wind2d, WindRegion2d};
use serde::{Deserialize, Serialize};

const CHUNK: f32 = 8.0;
const MAX_ROOTS: usize = 262_144;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Environment2d {
    pub wind: Wind2d,
    pub shadow: Shadow2d,
    pub foliage: Vec<FoliagePatch2d>,
    /// Ignore script-generated meadow patches on this map (not custom sprites).
    pub replace_scatter: bool,
    pub seasonal: bool,
    pub interaction_radius: f32,
    /// Tile name families that accept foliage. Empty keeps the free-form brush.
    pub ground_tiles: Vec<String>,
}

impl Default for Environment2d {
    fn default() -> Self {
        Self {
            wind: Wind2d::default(),
            shadow: Shadow2d::default(),
            foliage: Vec::new(),
            replace_scatter: false,
            seasonal: true,
            interaction_radius: 0.78,
            ground_tiles: vec!["grass".into(), "meadow".into()],
        }
    }
}

impl Environment2d {
    pub(super) fn from_legacy([x, y]: [f32; 2], wind: Option<[f32; 2]>) -> Self {
        let mut cfg = Self::default();
        cfg.shadow.angle = y.atan2(x).to_degrees();
        cfg.shadow.length = x.hypot(y);
        if let Some([strength, speed]) = wind {
            cfg.wind.strength = strength;
            cfg.wind.speed = speed;
        }
        cfg
    }

    fn permits(&self, name: &str) -> bool {
        self.ground_tiles.iter().any(|family| {
            name.strip_prefix(family.as_str())
                .is_some_and(|s| s.is_empty() || s.starts_with('_'))
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FoliagePatch2d {
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub density: f32,
    pub height: f32,
    pub seed: u64,
    pub species: FoliageSpecies2d,
    pub erase: bool,
    pub round: bool,
    pub tint: [f32; 3],
}

impl Default for FoliagePatch2d {
    fn default() -> Self {
        Self {
            min: [0.0; 2],
            max: [1.0; 2],
            density: 8.0,
            height: 0.9,
            seed: 1,
            species: FoliageSpecies2d::Grass,
            erase: false,
            round: true,
            tint: [1.0; 3],
        }
    }
}

impl FoliagePatch2d {
    fn distance(&self, [x, y]: [f32; 2]) -> f32 {
        let norm = |v: f32, i: usize| {
            (2.0 * v - self.min[i] - self.max[i]).abs()
                / (self.max[i] - self.min[i]).abs().max(0.001)
        };
        let (a, b) = (norm(x, 0), norm(y, 1));
        if self.round {
            a.hypot(b)
        } else {
            a.max(b)
        }
    }

    fn paint(&self, roots: &mut Vec<MultiMesh2dInstance>) {
        if self.erase {
            roots.retain(|m| self.distance(m.pos) > 1.0);
            return;
        }
        let extent = [
            (self.max[0] - self.min[0]).abs(),
            (self.max[1] - self.min[1]).abs(),
        ];
        let area = extent[0] * extent[1];
        if area <= 0.0 || self.density <= 0.0 || self.height <= 0.0 {
            return;
        }
        let count = ((area * self.density.min(64.0)).round() as usize)
            .max(1)
            .min(MAX_ROOTS.saturating_sub(roots.len()));
        let width = match self.species {
            FoliageSpecies2d::Shrub => 1.35,
            FoliageSpecies2d::Reed => 0.64,
            _ => 0.98,
        };
        let h = self.height.clamp(0.08, 2.5);
        for mut m in scatter_foliage_grid(self.min, self.max, count, self.seed, 0.14) {
            let [x, y] = m.pos;
            // A ragged perimeter and occasional low pockets break up large strokes.
            let d = self.distance(m.pos);
            if d > 1.0 {
                continue;
            }
            let ripple = (x * 3.7 + y * 1.4).sin() * (y * 2.35 - x).cos();
            let edge = (1.0 - d + ripple * 0.1).clamp(0.0, 0.25);
            let height = h * (0.65 + m.size[1] * 0.38 + ripple * 0.13) * (0.72 + 1.12 * edge);
            m.size = [height * width, height];
            for (c, t) in m.color.iter_mut().zip(self.tint) {
                *c *= t.clamp(0.0, 3.0);
            }
            m.uv_rect = self.species.frame(m.pos);
            roots.push(m);
        }
    }
}

#[derive(Debug)]
struct Plant {
    root: MultiMesh2dInstance,
    bend: f32,
    speed: f32,
    flatten: f32,
}

impl Plant {
    fn update(&mut self, actors: &[[f32; 3]], radius: f32, dt: f32) -> bool {
        let [x, y] = self.root.pos;
        let mut target = 0.0;
        let mut pressure = 0.0;
        for &[ax, ay, strength] in actors {
            let d = (x - ax).hypot(y - ay);
            if d >= radius {
                continue;
            }
            let weight = strength * (1.0 - d / radius).powi(2);
            if weight > pressure {
                pressure = weight;
                target = (x - ax) / d.max(radius * 0.19) * weight * 1.25;
            }
        }
        // Damped spring at the root. Bound the integration step for slow frames.
        let steps = (dt * 90.0).ceil().max(1.0) as u32;
        let h = dt / steps as f32;
        for _ in 0..steps {
            self.speed += ((target - self.bend) * 285.0 - self.speed * 22.0) * h;
            self.bend += self.speed * h;
            self.flatten += (pressure - self.flatten) * h * 14.0;
        }
        self.speed.abs() + self.bend.abs() + self.flatten > 0.001
    }
}

#[derive(Default)]
pub(super) struct Meadow2d {
    chunks: BTreeMap<(i32, i32), Vec<Plant>>,
    active: BTreeSet<(i32, i32)>,
    mask: bool,
}

fn chunk(x: f32, y: f32) -> (i32, i32) {
    ((y / CHUNK).floor() as i32, (x / CHUNK).floor() as i32)
}

impl Window2dSession {
    pub fn set_environment_preview_camera(&mut self, [x, y, w, h]: [f32; 4]) {
        self.environment_preview = true;
        self.cam.left = x;
        self.cam.top = y;
        self.cam.width = w.max(0.01);
        self.cam.height = h.max(0.01);
    }

    pub fn set_environment(&mut self, env: Environment2d) {
        let rebuild = self.environment.foliage != env.foliage
            || self.environment.replace_scatter != env.replace_scatter
            || self.environment.ground_tiles != env.ground_tiles;
        self.environment = env;
        if rebuild {
            self.rebuild_meadow();
        }
    }

    pub(super) fn rebuild_meadow(&mut self) {
        let mut roots = Vec::new();
        if !self.environment.replace_scatter {
            if let Some(patch) = self.zone_foliage.get(&self.current_map) {
                for mut m in patch.iter().take(MAX_ROOTS).cloned() {
                    let species = if m.wind_phase < 0.43 {
                        FoliageSpecies2d::Wildflower
                    } else {
                        FoliageSpecies2d::Grass
                    };
                    m.uv_rect = species.frame(m.pos);
                    roots.push(m);
                }
            }
        }
        for patch in &self.environment.foliage {
            patch.paint(&mut roots);
        }
        // Legacy free-form scatter may use a project with no grass tiles.
        // An explicit mask on painted strokes must never fail open.
        let mut meadow = Meadow2d {
            mask: !self.environment.ground_tiles.is_empty()
                && (!self.environment.foliage.is_empty()
                    || self.map.tileset().tiles().iter().any(|t| self.environment.permits(&t.name))),
            ..Default::default()
        };
        for root in roots {
            let [x, y] = root.pos;
            meadow.chunks.entry(chunk(x, y)).or_default().push(Plant {
                root,
                bend: 0.0,
                speed: 0.0,
                flatten: 0.0,
            });
        }
        self.meadow = meadow;
    }

    pub(crate) fn step_foliage(&mut self, dt: f32) {
        if self.meadow.chunks.is_empty() || dt <= 0.0 {
            return;
        }
        let mut actors = Vec::new();
        if let Some([x, y]) = self.active_player_pos() {
            actors.push([x, y, (1.0 - self.player_elev.z / 0.65).clamp(0.0, 1.0)]);
        }
        for npc in self.npcs.iter().filter(|n| n.map_id == self.current_map) {
            actors.push([npc.pos[0], npc.pos[1], 0.85]);
        }
        for a in self.livestock.animals_in_zone(&self.current_map) {
            actors.push([a.pos[0], a.pos[1], 0.65]);
        }
        let radius = self.environment.interaction_radius.clamp(0.0, 4.0);
        for &[x, y, _] in &actors {
            let (y0, x0) = chunk(x - radius, y - radius);
            let (y1, x1) = chunk(x + radius, y + radius);
            for cy in y0..=y1 {
                for cx in x0..=x1 {
                    self.meadow.active.insert((cy, cx));
                }
            }
        }
        let meadow = &mut self.meadow;
        meadow.active.retain(|id| {
            let Some(plants) = meadow.chunks.get_mut(id) else {
                return false;
            };
            let mut moving = false;
            for p in plants {
                moving |= p.update(&actors, radius, dt.min(0.15));
            }
            moving
        });
    }

    fn meadow_ground(&self, x: f32, y: f32) -> bool {
        if !self.meadow.mask {
            return true;
        }
        let [tx, ty] = self.map.world_to_cell(x, y, 0.0);
        let cell = self
            .map
            .layers()
            .iter()
            .enumerate()
            .filter(|(_, l)| l.visible && l.pass == agp::render2d::LayerPass::Ground)
            .filter_map(|(i, l)| self.map.get_tile(i, tx, ty).map(|c| ((l.order, i), c)))
            .max_by_key(|(key, _)| *key);
        cell.and_then(|(_, c)| self.map.tileset().tile(c.tile_id))
            .is_some_and(|t| !t.solid && self.environment.permits(&t.name))
    }

    pub(super) fn meadow_layers(
        &self,
        player: Option<[f32; 2]>,
    ) -> (Vec<MultiMesh2dInstance>, Vec<MultiMesh2dInstance>) {
        let mut back = Vec::new();
        let mut front = Vec::new();
        let cam = &self.cam;
        let (y0, x0) = chunk(cam.left - 3.0, cam.top - 3.0);
        let (y1, x1) = chunk(cam.left + cam.width + 3.0, cam.top + cam.height + 3.0);
        let tint = match (self.environment.seasonal, self.clock.season) {
            (true, Season::Summer) => [0.92, 1.04, 1.08],
            (true, Season::Autumn) => [1.05, 0.88, 0.90],
            (true, Season::Winter) => [1.18, 0.91, 1.85],
            _ => [1.0; 3],
        };
        for (&(_, cx), plants) in self.meadow.chunks.range((y0, x0)..=(y1, x1)) {
            if cx < x0 || cx > x1 {
                continue;
            }
            for plant in plants {
                let [x, y] = plant.root.pos;
                let h = plant.root.size[1];
                if x < cam.left - h
                    || x > cam.left + cam.width + h
                    || y < cam.top - 0.1
                    || y > cam.top + cam.height + h
                {
                    continue;
                }
                // Thin only at overview zoom. A stable root hash prevents flicker as the camera moves.
                let px = h * self.viewport[1] as f32 / cam.height;
                if px < 14.0
                    && plant.root.wind_phase > (px / 14.0).max(0.16) * std::f32::consts::TAU
                {
                    continue;
                }
                if !self.meadow_ground(x, y) {
                    continue;
                }
                let mut m = plant.root.clone();
                if self.living_world && self.environment.seasonal && self.clock.season == Season::Winter {
                    // Only the tops of the taller clumps protrude through snow.
                    if m.wind_phase > std::f32::consts::PI { continue; }
                    m.size[1] *= 0.63;
                    m.size[0] *= 0.83;
                }
                m.rotation += plant.bend;
                m.size[1] *= 1.0 - plant.flatten * 0.44;
                for (c, t) in m.color.iter_mut().zip(tint) {
                    *c *= t;
                }
                // The change of season develops in patches. Leave cool,
                // saturated leaves among the first gold tips.
                if self.environment.seasonal && self.clock.season == Season::Autumn {
                    m.color[0] *= 1.0 + 0.28 * (x * 1.8 + y * 1.45).sin();
                }
                if player.is_some_and(|[px, py]| {
                    y > py && y - py < h && (x - px).abs() < 0.55 + m.size[0] * 0.5
                }) {
                    front.push(m);
                } else {
                    back.push(m);
                }
            }
        }
        for layer in [&mut back, &mut front] {
            layer.sort_by(|a, b| a.pos[1].total_cmp(&b.pos[1]));
        }
        (back, front)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_brush_preserves_unerased_roots_and_supports_repainting() {
        let brush = FoliagePatch2d {
            min: [-2.0, -2.0],
            max: [2.0, 2.0],
            species: FoliageSpecies2d::Reed,
            ..Default::default()
        };
        let mut roots = vec![];
        brush.paint(&mut roots);
        assert!(roots.len() > 65);
        assert!(roots.iter().all(|m| brush.distance(m.pos) <= 1.0 && m.uv_rect[1] == 0.5));
        let before = roots.clone();
        let clear = FoliagePatch2d { erase: true, ..Default::default() };
        clear.paint(&mut roots);
        assert!(roots.len() < before.len());
        assert_eq!(roots, before.into_iter().filter(|m| clear.distance(m.pos) > 1.0).collect::<Vec<_>>());
        let n = roots.len();
        FoliagePatch2d { erase: false, ..clear }.paint(&mut roots);
        assert!(roots.len() > n);
    }

    #[test]
    fn plants_bend_away_from_nearest_foot_and_recover_after_it_leaves() {
        let root = scatter_foliage_grid([0.0;2], [1.0;2], 1, 7, 0.0).pop().unwrap();
        let [x,y]=root.pos;
        let mut plant=Plant {root, bend:0.0,speed:0.0,flatten:0.0};
        for _ in 0..12 {
            plant.update(&[[x+0.6,y,1.0],[x-0.2,y,1.0]], 0.9, 1.0/60.0);
        }
        assert!(plant.bend > 0.5 && plant.flatten > 0.4);
        for _ in 0..90 {plant.update(&[],0.9,1.0/60.0);}
        assert!(plant.bend.abs() < 0.001 && plant.flatten < 0.001);
        assert_eq!(plant.root.pos,[x,y]);
    }
}
