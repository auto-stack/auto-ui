//! Optional presentation data for seasonal tile/prop art, grounded action
//! sprites and villagers. The simulation continues to own all world positions.
use super::*;
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WorldArt {
    pub terrain_atlas: String,
    pub seasons: BTreeMap<String, SeasonalArt>,
    pub actors: BTreeMap<String, ActorArt>,
    pub clips: BTreeMap<String, ClipArt>,
    pub interactions: BTreeMap<String, String>,
    pub accents: BTreeMap<String, Accent>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    Steam,
    Glint,
    Embers,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SeasonalArt {
    pub terrain: String,
    pub props: BTreeMap<String, ItemIconDoc>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorArt {
    // Each row shares an atlas and a foot baseline. West mirrors east.
    pub atlas: String,
    pub idle: [u32; 4],
    pub greet: [u32; 4],
    pub step: [u32; 4],
    pub pass: [u32; 4],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipArt {
    pub atlas: String,
    pub poses: Vec<Pose>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pose {
    pub rect: [u32; 4],
    /// Pixel position of the character's weight-bearing foot, relative to the frame.
    pub pivot: [f32; 2],
    pub pixels_per_unit: f32,
}

impl Pose {
    fn entity(&self, atlas: &str, pos: [f32; 2], flip: bool, elevation: f32) -> TileMapV2Entity {
        let [_, _, w, h] = self.rect;
        let scale = 1. / self.pixels_per_unit.max(1.);
        let dx = (w as f32 * 0.5 - self.pivot[0]) * scale;
        TileMapV2Entity {
            atlas: atlas.to_owned(),
            rect: self.rect,
            world_pos: [
                pos[0] + if flip { -dx } else { dx },
                pos[1] - elevation + (h as f32 * 0.5 - self.pivot[1]) * scale,
            ],
            size: [w as f32 * scale, h as f32 * scale],
            foot_y: pos[1],
            flip_x: flip,
            color: [1.; 4],
        }
    }
}

#[derive(Default)]
pub(super) struct ActorMotion {
    stride: f32,
    moving: bool,
    left: bool,
    rest: f32,
}

impl ActorMotion {
    pub(super) fn advance(&mut self, before: [f32; 2], after: [f32; 2], dt: f32) {
        let dx = after[0] - before[0];
        let distance = dx.hypot(after[1] - before[1]);
        self.moving = distance > 0.0001 && distance < 2.;
        if self.moving {
            if dx.abs() > 0.0001 {
                self.left = dx < 0.;
            }
            self.stride = (self.stride + distance / 0.63).fract();
            self.rest = 0.;
        } else {
            self.rest += dt;
        }
    }
}

pub(super) fn parse_season(name: &str) -> Option<Season> {
    match name.trim().to_ascii_lowercase().as_str() {
        "spring" => Some(Season::Spring),
        "summer" => Some(Season::Summer),
        "autumn" | "fall" => Some(Season::Autumn),
        "winter" => Some(Season::Winter),
        _ => None,
    }
}

impl Window2dSession {
    pub(super) fn step_villagers(&mut self, dt: f32) {
        for npc in &mut self.npcs {
            let start = npc.pos;
            npc.step_schedule(&self.clock, &self.nav_grids, dt);
            if self.world_art.actors.contains_key(&npc.id) {
                self.actor_motion
                    .entry(npc.id.clone())
                    .or_default()
                    .advance(start, npc.pos, dt);
            }
        }
    }

    pub fn set_season(&mut self, season: Season) {
        self.clock.season = season;
        self.season = season.label().into();
    }

    fn seasonal_art(&self) -> Option<&SeasonalArt> {
        if self
            .zone_docs
            .get(&self.current_map)
            .is_some_and(|z| z.indoor)
        {
            return None;
        }
        self.world_art.seasons.get(self.clock.season.label())
    }

    pub(super) fn tile_skin(&self) -> Option<(&str, &str)> {
        let target = self.seasonal_art()?.terrain.as_str();
        (!target.is_empty()).then_some((&self.world_art.terrain_atlas, target))
    }

    pub(super) fn actor_sprite(
        &self,
        id: &str,
        pos: [f32; 2],
        mut size: [f32; 2],
    ) -> Option<TileMapV2Entity> {
        let art = self.world_art.actors.get(id)?;
        let motion = self.actor_motion.get(id);
        let speaking = self
            .active_dialogue
            .as_ref()
            .is_some_and(|d| d.active && d.npc_id == id);
        let phase = self.elapsed_sec + pos[0] * 1.37 + pos[1] * 0.62;
        let (rect, flip_x, lift) = if let Some(m) = motion.filter(|m| m.moving && !speaking) {
            let passing = m.stride >= 0.5;
            (
                if passing { art.pass } else { art.step },
                m.left,
                0.048 * (m.stride * std::f32::consts::PI).sin(),
            )
        } else {
            let nearby = self
                .active_player_pos()
                .is_some_and(|p| (p[0] - pos[0]).hypot(p[1] - pos[1]) < 3.1);
            let greeting = speaking
                || (nearby
                    && (phase.rem_euclid(6.7) < 1.05 || motion.is_some_and(|m| m.rest < 0.9)));
            size[1] *= 1. + 0.009 * (phase * 2.7).sin();
            (if greeting { art.greet } else { art.idle }, false, 0.)
        };
        Some(TileMapV2Entity {
            atlas: art.atlas.clone(),
            rect,
            size,
            flip_x,
            color: [1.; 4],
            world_pos: [pos[0], pos[1] - 0.47 * size[1] - lift],
            foot_y: pos[1],
        })
    }

    pub(super) fn prop_sprite(&self, prop: &PropDoc) -> TileMapV2Entity {
        if let Some(spent) = self.spent_sprite(prop) {
            return spent;
        }
        if let Some(actor) =
            self.actor_sprite(&prop.id, [prop.world_pos[0], prop.foot_y], prop.size)
        {
            return actor;
        }
        let skin = self.seasonal_art().and_then(|art| art.props.get(&prop.id));
        TileMapV2Entity {
            atlas: skin.map_or(&prop.atlas, |s| &s.atlas).clone(),
            rect: skin.map_or(prop.rect, |s| s.rect),
            size: prop.size,
            world_pos: prop.world_pos,
            foot_y: prop.foot_y,
            flip_x: false,
            color: [1.; 4],
        }
    }

    pub(super) fn action_sprite(&self, pos: [f32; 2], elevation: f32) -> Option<TileMapV2Entity> {
        let graph = self.anim_graph.as_ref()?;
        if let Some((key, tier, face, time)) = self.trade_pose() {
            let clip = self.trade_clip_at(key, tier)?;
            let art = match face {
                FacingDir::North => self.world_art.clips.get(&format!("{clip}:north")),
                FacingDir::South => self.world_art.clips.get(&format!("{clip}:south")),
                _ => None,
            }.or_else(|| self.world_art.clips.get(clip))?;
            // Three hand-posed extremes with a short recovery. Older projects
            // store repeated hold frames, which still follow their original timing.
            let index = if art.poses.len() == 3 {
                if time < 0.22 || (time >= 0.82 && key != "fishing") { 0 }
                else if time < 0.48 { 1 } else { 2 }
            } else {
                ((time * art.poses.len() as f32) as usize).min(art.poses.len().saturating_sub(1))
            };
            let pose = art.poses.get(index)?;
            let mut sprite = pose.entity(&art.atlas, pos, face == FacingDir::West, elevation);
            // Transfer weight onto the leading foot, then settle back onto the
            // exact same world anchor. Preserve the source shape and foot depth.
            if key != "fishing" {
                let pulse = |centre: f32, width: f32| {
                    let u = ((time - centre).abs() / width).min(1.);
                    1. - u * u * (3. - 2. * u)
                };
                let stride = if matches!(key, "combat" | "mining" | "lumber") { 0.17 } else { 0.075 };
                let weight = stride * (pulse(0.56, 0.30) - 0.38 * pulse(0.34, 0.24));
                match face {
                    FacingDir::West => sprite.world_pos[0] -= weight,
                    FacingDir::East => sprite.world_pos[0] += weight,
                    FacingDir::North => sprite.world_pos[1] -= weight * 0.55,
                    FacingDir::South => sprite.world_pos[1] += weight * 0.55,
                    _ => {}
                }
            }
            return Some(sprite);
        }
        let rod = self.trade_clip("fishing").unwrap_or("fishing");
        let (name, index) = match self.fishing.phase {
            FishingPhase::Casting => (rod, 0),
            FishingPhase::WaitingBite => (rod, 1),
            FishingPhase::BiteAlert | FishingPhase::Reeling => (rod, 2),
            _ => {
                if !self.world_art.clips.contains_key(&graph.state) {
                    return None;
                }
                (graph.state.as_str(), graph.sample()?.frame_index)
            }
        };
        let variant = match graph.facing {
            FacingDir::North => Some("north"),
            FacingDir::South => Some("south"),
            _ => None,
        };
        let art = variant
            .and_then(|v| self.world_art.clips.get(&format!("{name}:{v}")))
            .or_else(|| self.world_art.clips.get(name))?;
        let pose = art.poses.get(index)?;
        Some(pose.entity(&art.atlas, pos, graph.facing.mirrored_source().1, elevation))
    }

    pub(super) fn outdoor_grade(&self, cfg: &mut PostFx2dConfig) {
        if self.is_dusk {
            cfg.canopy_light = 0.;
        }
        if self.clock.season == Season::Winter {
            cfg.temperature -= 0.055;
            cfg.canopy_light *= 0.32;
            cfg.bloom_enabled = false;
        }
        match self.clock.weather {
            Weather::Rain => {
                cfg.temperature -= 0.11;
                cfg.saturation *= 0.86;
                cfg.fog_density = cfg.fog_density.max(0.095);
                cfg.fog_color = [0.12, 0.22, 0.32];
            }
            Weather::Snow => {
                cfg.temperature -= 0.04;
                cfg.fog_density = cfg.fog_density.max(0.07);
                cfg.fog_color = [0.44, 0.58, 0.72];
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asymmetric_tool_pose_mirrors_about_feet_even_during_a_jump() {
        let pose = Pose {
            rect: [0, 0, 360, 300],
            pivot: [100., 290.],
            pixels_per_unit: 200.,
        };
        for flip in [false, true] {
            let sprite = pose.entity("hoe", [5., 6.], flip, 0.5);
            assert_eq!(sprite.foot_y, 6.);
            assert!((sprite.world_pos[0] - if flip { 4.6 } else { 5.4 }).abs() < 0.0001);
            assert!((sprite.world_pos[1] - 4.8).abs() < 0.0001);
        }
    }

    #[test]
    fn npc_stride_uses_distance_and_ignores_teleportation() {
        let mut m = ActorMotion::default();
        m.advance([2., 1.], [1.6, 1.], 0.1);
        assert!(m.moving && m.left && m.stride > 0.5);
        let stride = m.stride;
        m.advance([1.6, 1.], [15., 1.], 0.1);
        assert!(!m.moving && m.stride == stride);
    }
}
