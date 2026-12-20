//! Sprite animation state machine (`SpriteAnimGraph`), directional mirroring,
//! single-fire frame events (`AnimNotify`), and layered `PaperDollRig` compositing.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::sprite_fx::{SpriteBlendMode, SpriteEffect, SpriteFxCmd};
use crate::renderer::sprite::frame_uv;

/// Cardinal / ordinal 2D character facing direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FacingDir {
    North,
    NorthEast,
    East,
    SouthEast,
    #[default]
    South,
    SouthWest,
    West,
    NorthWest,
}

impl FacingDir {
    pub fn from_delta(dx: f32, dy: f32, eight_way: bool) -> Option<Self> {
        let len2 = dx * dx + dy * dy;
        if len2 < 1e-6 {
            return None;
        }
        let deg = dy.atan2(dx).to_degrees();
        if !eight_way {
            return Some(if (-45.0..=45.0).contains(&deg) {
                Self::East
            } else if (45.0..135.0).contains(&deg) {
                Self::South
            } else if (-135.0..-45.0).contains(&deg) {
                Self::North
            } else {
                Self::West
            });
        }
        let sector = (((deg + 360.0 + 22.5) % 360.0) / 45.0).floor() as i32;
        Some(match sector {
            0 => Self::East,
            1 => Self::SouthEast,
            2 => Self::South,
            3 => Self::SouthWest,
            4 => Self::West,
            5 => Self::NorthWest,
            6 => Self::North,
            _ => Self::NorthEast,
        })
    }

    pub fn mirrored_source(self) -> (Self, bool) {
        match self {
            Self::West => (Self::East, true),
            Self::NorthWest => (Self::NorthEast, true),
            Self::SouthWest => (Self::SouthEast, true),
            other => (other, false),
        }
    }
}

/// Frame-locked notification trigger inside an animation clip.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimNotifyDef {
    pub frame: usize,
    pub event: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AnimNotifyEvent {
    pub state: String,
    pub frame: usize,
    pub event: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimClipDef {
    pub fps: f32,
    #[serde(default = "default_true")]
    pub looping: bool,
    pub frames: Vec<[u32; 4]>,
    #[serde(default)]
    pub notifies: Vec<AnimNotifyDef>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnimSample {
    pub state: String,
    pub facing: FacingDir,
    pub frame_index: usize,
    pub rect: [u32; 4],
    pub flip_x: bool,
    pub finished: bool,
}

#[derive(Clone, Debug)]
pub struct SpriteAnimGraph {
    clips: BTreeMap<String, AnimClipDef>,
    pub state: String,
    pub facing: FacingDir,
    pub elapsed: f32,
    pub return_state: Option<String>,
    fired_frames: BTreeSet<usize>,
    prev_frame: Option<usize>,
}

impl SpriteAnimGraph {
    pub fn new(initial_state: impl Into<String>) -> Self {
        Self {
            clips: BTreeMap::new(),
            state: initial_state.into(),
            facing: FacingDir::South,
            elapsed: 0.0,
            return_state: None,
            fired_frames: BTreeSet::new(),
            prev_frame: None,
        }
    }

    pub fn add_clip(&mut self, key: impl Into<String>, clip: AnimClipDef) {
        self.clips.insert(key.into(), clip);
    }

    fn resolve_clip_key(&self, state: &str, facing: FacingDir) -> Option<(String, bool)> {
        let dir_suffix = match facing {
            FacingDir::North => "north",
            FacingDir::NorthEast => "north_east",
            FacingDir::East => "east",
            FacingDir::SouthEast => "south_east",
            FacingDir::South => "south",
            FacingDir::SouthWest => "south_west",
            FacingDir::West => "west",
            FacingDir::NorthWest => "north_west",
        };
        let exact = format!("{state}:{dir_suffix}");
        if self.clips.contains_key(&exact) {
            return Some((exact, false));
        }
        let (mir_dir, flip) = facing.mirrored_source();
        if flip {
            let mir_suffix = match mir_dir {
                FacingDir::East => "east",
                FacingDir::NorthEast => "north_east",
                FacingDir::SouthEast => "south_east",
                _ => dir_suffix,
            };
            let mir_key = format!("{state}:{mir_suffix}");
            if self.clips.contains_key(&mir_key) {
                return Some((mir_key, true));
            }
        }
        // Fallback to 4-way nearest or bare state name.
        if self.clips.contains_key(state) {
            return Some((state.to_string(), flip));
        }
        let side = format!("{state}:east");
        if self.clips.contains_key(&side) {
            return Some((side, flip));
        }
        let south = format!("{state}:south");
        if self.clips.contains_key(&south) {
            return Some((south, false));
        }
        None
    }

    pub fn set_state(&mut self, state: &str, return_state: Option<String>) {
        if self.state == state && return_state.is_none() {
            return;
        }
        self.state = state.to_string();
        self.elapsed = 0.0;
        self.return_state = return_state;
        self.fired_frames.clear();
        self.prev_frame = None;
    }

    pub fn step(&mut self, dt: f32) -> Vec<AnimNotifyEvent> {
        let mut events = Vec::new();
        if !dt.is_finite() || dt < 0.0 {
            return events;
        }
        let Some((clip_key, _)) = self.resolve_clip_key(&self.state, self.facing) else {
            return events;
        };
        let Some(clip) = self.clips.get(&clip_key).cloned() else {
            return events;
        };
        if clip.frames.is_empty() || clip.fps <= 0.0 {
            return events;
        }

        let prev_elapsed = self.elapsed;
        self.elapsed += dt;
        let len = clip.frames.len();
        let raw_step = (self.elapsed * clip.fps).floor() as usize;
        let prev_cycle = (prev_elapsed * clip.fps).floor() as usize / len;
        let cur_cycle = raw_step / len;
        if clip.looping && cur_cycle > prev_cycle {
            self.fired_frames.clear();
        }

        let frame_idx = if clip.looping {
            raw_step % len
        } else {
            raw_step.min(len - 1)
        };

        let start_frame = self.prev_frame.map(|p| p + 1).unwrap_or(0);
        let check_end = if clip.looping && cur_cycle > prev_cycle {
            len - 1
        } else {
            frame_idx
        };
        for f in start_frame..=check_end {
            if !self.fired_frames.contains(&f) {
                for n in &clip.notifies {
                    if n.frame == f {
                        events.push(AnimNotifyEvent {
                            state: self.state.clone(),
                            frame: f,
                            event: n.event.clone(),
                        });
                    }
                }
                self.fired_frames.insert(f);
            }
        }
        if clip.looping && cur_cycle > prev_cycle {
            for f in 0..=frame_idx {
                if !self.fired_frames.contains(&f) {
                    for n in &clip.notifies {
                        if n.frame == f {
                            events.push(AnimNotifyEvent {
                                state: self.state.clone(),
                                frame: f,
                                event: n.event.clone(),
                            });
                        }
                    }
                    self.fired_frames.insert(f);
                }
            }
        }
        self.prev_frame = Some(frame_idx);

        if !clip.looping && raw_step >= len {
            if let Some(ret) = self.return_state.take() {
                self.set_state(&ret, None);
            }
        }
        events
    }

    /// Duration of the resolved clip for the current facing, in seconds.
    pub fn clip_duration(&self) -> Option<f32> {
        let (key, _) = self.resolve_clip_key(&self.state, self.facing)?;
        let clip = self.clips.get(&key)?;
        (clip.fps.is_finite() && clip.fps > 0. && !clip.frames.is_empty())
            .then(|| clip.frames.len() as f32 / clip.fps)
    }

    pub fn sample(&self) -> Option<AnimSample> {
        let (clip_key, flip_x) = self.resolve_clip_key(&self.state, self.facing)?;
        let clip = self.clips.get(&clip_key)?;
        if clip.frames.is_empty() {
            return None;
        }
        let fps = clip.fps.max(0.001);
        let raw_step = (self.elapsed.max(0.0) * fps).floor() as usize;
        let len = clip.frames.len();
        let (frame_index, finished) = if clip.looping {
            (raw_step % len, false)
        } else {
            (raw_step.min(len - 1), raw_step >= len)
        };
        Some(AnimSample {
            state: self.state.clone(),
            facing: self.facing,
            frame_index,
            rect: clip.frames[frame_index],
            flip_x,
            finished,
        })
    }
}

/// Paper-doll compositing slots aligned to the character's foot anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperDollSlot {
    Body,
    Pants,
    Shirt,
    Hair,
    Hat,
    Tool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaperDollLayer {
    pub slot: PaperDollSlot,
    pub atlas: String,
    #[serde(default)]
    pub rect_offset: [i32; 2],
    #[serde(default = "default_white")]
    pub tint: [f32; 4],
    #[serde(default)]
    pub z_order: i32,
    #[serde(default = "default_true")]
    pub visible: bool,
}

fn default_white() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaperDollRig {
    pub layers: Vec<PaperDollLayer>,
}

impl PaperDollRig {
    pub fn set_slot_tint(&mut self, slot: PaperDollSlot, color: [f32; 4]) {
        for layer in &mut self.layers {
            if layer.slot == slot {
                layer.tint = color;
            }
        }
    }

    pub fn compose(
        &self,
        sample: &AnimSample,
        world_foot: [f32; 2],
        size: [f32; 2],
        elevation: f32,
        elev_scale: f32,
        effect: SpriteEffect,
        atlas_sizes: &BTreeMap<String, [u32; 2]>,
    ) -> Result<Vec<SpriteFxCmd>, String> {
        let mut active: Vec<&PaperDollLayer> =
            self.layers.iter().filter(|l| l.visible).collect();
        active.sort_by_key(|l| (l.z_order, l.slot));

        let center = [world_foot[0], world_foot[1] - elevation * elev_scale];
        let mut out = Vec::with_capacity(active.len());
        for layer in active {
            let dims = atlas_sizes
                .get(&layer.atlas)
                .ok_or_else(|| format!("paper_doll unknown atlas {:?}", layer.atlas))?;
            let rx = (sample.rect[0] as i32 + layer.rect_offset[0]).max(0) as u32;
            let ry = (sample.rect[1] as i32 + layer.rect_offset[1]).max(0) as u32;
            let rect = [rx, ry, sample.rect[2], sample.rect[3]];
            let uv = frame_uv(rect, dims[0], dims[1], sample.flip_x)?;
            out.push(SpriteFxCmd {
                center,
                size,
                pivot: [0.5, 1.0],
                rotation: 0.0,
                uv,
                color: layer.tint,
                texture: layer.atlas.clone(),
                blend_mode: SpriteBlendMode::Alpha,
                effect,
            });
        }
        Ok(out)
    }
}
