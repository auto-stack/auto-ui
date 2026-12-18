//! Phase 17 Frame-Data Action Timeline: Hitbox/Hurtbox/Guardbox frame tracks,
//! collision-safe Root Motion extraction, bone pose tracks, and unified
//! Afterimage / SlashRibbon / WeaponTrail VFX cues (`D-2D-65` .. `D-2D-67`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::combat2d::{CombatBox2d, CombatBoxKind};
use crate::render2d::skeleton2d::Skeleton2d;

fn default_fps() -> f32 {
    24.0
}

fn default_total_frames() -> usize {
    16
}

fn default_true() -> bool {
    true
}

fn default_box_size() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_afterimage_interval() -> f32 {
    0.05
}

fn default_afterimage_age() -> f32 {
    0.22
}

fn default_trail_width() -> f32 {
    0.18
}

fn default_trail_points() -> usize {
    10
}

fn default_tint() -> [f32; 4] {
    [0.42, 0.88, 1.0, 0.65]
}

fn default_ribbon_color() -> [f32; 4] {
    [1.0, 0.72, 0.25, 0.92]
}

/// Inclusive discrete frame window `[start_frame, end_frame]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameWindow2d {
    pub start_frame: usize,
    pub end_frame: usize,
}

impl FrameWindow2d {
    pub fn contains(self, frame: usize) -> bool {
        frame >= self.start_frame && frame <= self.end_frame.max(self.start_frame)
    }
}

/// Keyframe on a [`CombatBoxTrack2d`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoxKeyframe2d {
    pub frame: usize,
    #[serde(default = "default_true")]
    pub active: bool,
    #[serde(default)]
    pub offset: [f32; 2],
    #[serde(default = "default_box_size")]
    pub size: [f32; 2],
    #[serde(default)]
    pub damage: i32,
    #[serde(default)]
    pub knockback: f32,
    #[serde(default)]
    pub hitstop_sec: f32,
    #[serde(default)]
    pub posture_damage: f32,
}

/// Single Hitbox / Hurtbox / Guardbox timeline track supporting frame toggle & linear interpolation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CombatBoxTrack2d {
    pub id: String,
    #[serde(default)]
    pub kind: CombatBoxKind,
    #[serde(default)]
    pub keyframes: Vec<BoxKeyframe2d>,
}

impl CombatBoxTrack2d {
    pub fn sort_keys(&mut self) {
        self.keyframes.sort_by_key(|k| k.frame);
    }

    pub fn sample_at_frame_f32(&self, frame_f: f32) -> Option<CombatBox2d> {
        if self.keyframes.is_empty() {
            return None;
        }
        let mut keys = self.keyframes.clone();
        keys.sort_by_key(|k| k.frame);
        let idx = keys.iter().rposition(|k| (k.frame as f32) <= frame_f + 1e-4)?;
        let k0 = &keys[idx];
        if !k0.active {
            return None;
        }
        let mut offset = k0.offset;
        let mut size = k0.size;
        let mut end_frame = k0.frame;
        if let Some(k1) = keys.get(idx + 1) {
            end_frame = k1.frame;
            if k1.active && k1.frame > k0.frame {
                let u = ((frame_f - k0.frame as f32) / (k1.frame - k0.frame) as f32)
                    .clamp(0.0, 1.0);
                offset = [
                    k0.offset[0] + (k1.offset[0] - k0.offset[0]) * u,
                    k0.offset[1] + (k1.offset[1] - k0.offset[1]) * u,
                ];
                size = [
                    k0.size[0] + (k1.size[0] - k0.size[0]) * u,
                    k0.size[1] + (k1.size[1] - k0.size[1]) * u,
                ];
            }
        }
        Some(CombatBox2d {
            id: self.id.clone(),
            kind: self.kind,
            offset,
            size,
            start_frame: k0.frame,
            end_frame,
            damage: k0.damage,
            knockback: k0.knockback,
            hitstop_sec: k0.hitstop_sec,
            posture_damage: k0.posture_damage,
        })
    }
}

/// Bone local angle keyframe inside an action timeline clip.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BonePoseKey2d {
    pub frame: usize,
    pub angle_rad: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BonePoseTrack2d {
    pub bone_idx: usize,
    #[serde(default)]
    pub keyframes: Vec<BonePoseKey2d>,
}

impl BonePoseTrack2d {
    pub fn sample_at_frame_f32(&self, frame_f: f32) -> Option<f32> {
        if self.keyframes.is_empty() {
            return None;
        }
        let mut keys = self.keyframes.clone();
        keys.sort_by_key(|k| k.frame);
        if frame_f <= keys[0].frame as f32 || keys.len() == 1 {
            return Some(keys[0].angle_rad);
        }
        for w in keys.windows(2) {
            let (k0, k1) = (w[0], w[1]);
            if frame_f <= k1.frame as f32 {
                let span = (k1.frame.saturating_sub(k0.frame)).max(1) as f32;
                let u = ((frame_f - k0.frame as f32) / span).clamp(0.0, 1.0);
                return Some(k0.angle_rad + (k1.angle_rad - k0.angle_rad) * u);
            }
        }
        keys.last().map(|k| k.angle_rad)
    }
}

/// Cumulative local displacement keyframe extracted into physics/tile-safe Root Motion (`D-2D-66`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RootMotionKey2d {
    pub frame: usize,
    pub pos: [f32; 2],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RootMotionTrack2d {
    #[serde(default)]
    pub keyframes: Vec<RootMotionKey2d>,
}

impl RootMotionTrack2d {
    pub fn sample_pos(&self, time_sec: f32, fps: f32) -> [f32; 2] {
        if self.keyframes.is_empty() {
            return [0.0, 0.0];
        }
        let frame_f = (time_sec.max(0.0)) * fps.max(1.0);
        let mut keys = self.keyframes.clone();
        keys.sort_by_key(|k| k.frame);
        if frame_f <= keys[0].frame as f32 || keys.len() == 1 {
            return keys[0].pos;
        }
        for w in keys.windows(2) {
            let (k0, k1) = (w[0], w[1]);
            if frame_f <= k1.frame as f32 {
                let span = (k1.frame.saturating_sub(k0.frame)).max(1) as f32;
                let u = ((frame_f - k0.frame as f32) / span).clamp(0.0, 1.0);
                return [
                    k0.pos[0] + (k1.pos[0] - k0.pos[0]) * u,
                    k0.pos[1] + (k1.pos[1] - k0.pos[1]) * u,
                ];
            }
        }
        keys.last().map_or([0.0, 0.0], |k| k.pos)
    }

    pub fn extract_delta(
        &self,
        prev_t: f32,
        cur_t: f32,
        fps: f32,
        facing_x: f32,
        duration_sec: f32,
        looping: bool,
    ) -> [f32; 2] {
        if self.keyframes.is_empty() {
            return [0.0, 0.0];
        }
        let sign_x = if facing_x < 0.0 { -1.0 } else { 1.0 };
        let (dx, dy) = if looping && cur_t < prev_t {
            let p_prev = self.sample_pos(prev_t, fps);
            let p_end = self.sample_pos(duration_sec, fps);
            let p_start = self.sample_pos(0.0, fps);
            let p_cur = self.sample_pos(cur_t, fps);
            (
                (p_end[0] - p_prev[0]) + (p_cur[0] - p_start[0]),
                (p_end[1] - p_prev[1]) + (p_cur[1] - p_start[1]),
            )
        } else {
            let p0 = self.sample_pos(prev_t, fps);
            let p1 = self.sample_pos(cur_t, fps);
            (p1[0] - p0[0], p1[1] - p0[1])
        };
        [dx * sign_x, dy]
    }
}

/// VFX cue type emitted on the unified [`ActionTimelineClip2d`] FX track (`D-2D-67`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActionVfxKind {
    Afterimage {
        #[serde(default = "default_afterimage_interval")]
        interval_sec: f32,
        #[serde(default = "default_tint")]
        tint: [f32; 4],
        #[serde(default = "default_afterimage_age")]
        max_age: f32,
    },
    SlashRibbon {
        inner_radius: f32,
        outer_radius: f32,
        start_rad: f32,
        end_rad: f32,
        #[serde(default = "default_ribbon_color")]
        color: [f32; 4],
        #[serde(default)]
        bone_idx: Option<usize>,
    },
    WeaponTrail {
        bone_idx: usize,
        #[serde(default = "default_trail_width")]
        width: f32,
        #[serde(default = "default_ribbon_color")]
        color: [f32; 4],
        #[serde(default = "default_trail_points")]
        max_points: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionVfxCue2d {
    pub id: String,
    pub start_frame: usize,
    pub end_frame: usize,
    #[serde(flatten)]
    pub kind: ActionVfxKind,
}

impl ActionVfxCue2d {
    pub fn is_active_at(&self, frame: usize) -> bool {
        frame >= self.start_frame && frame <= self.end_frame.max(self.start_frame)
    }
}

/// Full frame-data action clip combining combat boxes, bone poses, Root Motion, and VFX cues.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionTimelineClip2d {
    pub id: String,
    #[serde(default)]
    pub skeleton_id: Option<String>,
    #[serde(default = "default_fps")]
    pub fps: f32,
    #[serde(default = "default_total_frames")]
    pub total_frames: usize,
    #[serde(default)]
    pub looping: bool,
    #[serde(default)]
    pub box_tracks: Vec<CombatBoxTrack2d>,
    #[serde(default)]
    pub bone_tracks: Vec<BonePoseTrack2d>,
    #[serde(default)]
    pub root_motion: RootMotionTrack2d,
    #[serde(default)]
    pub vfx_cues: Vec<ActionVfxCue2d>,
    #[serde(default)]
    pub iframe_ranges: Vec<FrameWindow2d>,
    #[serde(default)]
    pub cancel_ranges: Vec<FrameWindow2d>,
    #[serde(default)]
    pub parry_ranges: Vec<FrameWindow2d>,
}

impl ActionTimelineClip2d {
    pub fn duration_sec(&self) -> f32 {
        (self.total_frames.max(1) as f32) / self.fps.max(1.0)
    }

    pub fn sample_at_frame(&self, frame: usize) -> ActionFrameSample2d {
        let f = frame.min(self.total_frames.max(1));
        self.sample_at_frame_f32(f as f32)
    }

    pub fn sample_at_time(&self, time_sec: f32) -> ActionFrameSample2d {
        let max_f = self.total_frames.max(1) as f32;
        let frame_f = (time_sec.max(0.0) * self.fps.max(1.0)).clamp(0.0, max_f);
        self.sample_at_frame_f32(frame_f)
    }

    fn sample_at_frame_f32(&self, frame_f: f32) -> ActionFrameSample2d {
        let frame = (frame_f.floor() as usize).min(self.total_frames);
        let boxes = self
            .box_tracks
            .iter()
            .filter_map(|tr| tr.sample_at_frame_f32(frame_f))
            .collect();
        let bone_angles = self
            .bone_tracks
            .iter()
            .filter_map(|tr| tr.sample_at_frame_f32(frame_f).map(|a| (tr.bone_idx, a)))
            .collect();
        let time_sec = frame_f / self.fps.max(1.0);
        let root_motion_pos = self.root_motion.sample_pos(time_sec, self.fps);
        let active_vfx_ids = self
            .vfx_cues
            .iter()
            .filter(|c| c.is_active_at(frame))
            .map(|c| c.id.clone())
            .collect();
        ActionFrameSample2d {
            frame,
            frame_f,
            boxes,
            bone_angles,
            root_motion_pos,
            active_vfx_ids,
            is_iframe: self.iframe_ranges.iter().any(|w| w.contains(frame)),
            is_cancelable: self.cancel_ranges.iter().any(|w| w.contains(frame)),
            is_parrying: self.parry_ranges.iter().any(|w| w.contains(frame)),
        }
    }
}

/// Snapshot sampled at one timeline time/frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActionFrameSample2d {
    pub frame: usize,
    pub frame_f: f32,
    pub boxes: Vec<CombatBox2d>,
    pub bone_angles: Vec<(usize, f32)>,
    pub root_motion_pos: [f32; 2],
    pub active_vfx_ids: Vec<String>,
    pub is_iframe: bool,
    pub is_cancelable: bool,
    pub is_parrying: bool,
}

/// Active afterimage spawn instruction returned by [`ActionTimelinePlayer2d::step`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AfterimageSpawnCmd2d {
    pub tint: [f32; 4],
    pub max_age: f32,
}

/// Active slash ribbon spawn instruction returned by [`ActionTimelinePlayer2d::step`].
#[derive(Clone, Debug, PartialEq)]
pub struct SlashRibbonSpawnCmd2d {
    pub cue_id: String,
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub start_rad: f32,
    pub end_rad: f32,
    pub color: [f32; 4],
    pub bone_idx: Option<usize>,
}

/// Active weapon trail sampling instruction returned by [`ActionTimelinePlayer2d::step`].
#[derive(Clone, Debug, PartialEq)]
pub struct WeaponTrailSampleCmd2d {
    pub bone_idx: usize,
    pub width: f32,
    pub color: [f32; 4],
    pub max_points: usize,
}

/// Step output produced per frame while playing an [`ActionTimelineClip2d`].
#[derive(Clone, Debug, Default)]
pub struct ActionStepResult2d {
    pub root_delta: [f32; 2],
    pub active_boxes: Vec<CombatBox2d>,
    pub slash_spawns: Vec<SlashRibbonSpawnCmd2d>,
    pub afterimages: Vec<AfterimageSpawnCmd2d>,
    pub trail_samples: Vec<WeaponTrailSampleCmd2d>,
    pub is_iframe: bool,
    pub is_cancelable: bool,
    pub is_parrying: bool,
    pub cues_fired: usize,
}

/// Stateful runtime player driving [`ActionTimelineClip2d`] playback and VFX deduplication.
#[derive(Clone, Debug, Default)]
pub struct ActionTimelinePlayer2d {
    pub active_clip: Option<String>,
    pub elapsed: f32,
    pub facing_x: f32,
    pub fired_slash_cues: BTreeSet<String>,
    pub hit_targets: BTreeSet<String>,
    afterimage_accum: f32,
}

impl ActionTimelinePlayer2d {
    pub fn play(&mut self, clip_id: &str, facing_x: f32) {
        self.active_clip = Some(clip_id.to_string());
        self.elapsed = 0.0;
        self.facing_x = if facing_x < 0.0 { -1.0 } else { 1.0 };
        self.fired_slash_cues.clear();
        self.hit_targets.clear();
        self.afterimage_accum = 0.0;
    }

    pub fn is_playing(&self) -> bool {
        self.active_clip.is_some()
    }

    pub fn mark_hit_target(&mut self, target_id: &str) -> bool {
        self.hit_targets.insert(target_id.to_string())
    }

    pub fn step(
        &mut self,
        dt: f32,
        clips: &[ActionTimelineClip2d],
        skeletons: &mut [Skeleton2d],
    ) -> ActionStepResult2d {
        let mut out = ActionStepResult2d::default();
        let Some(clip_id) = self.active_clip.clone() else {
            return out;
        };
        let Some(clip) = clips.iter().find(|c| c.id == clip_id) else {
            self.active_clip = None;
            return out;
        };
        let dur = clip.duration_sec();
        let prev_t = self.elapsed;
        let raw_next = prev_t + dt.max(0.0);
        let finished = !clip.looping && raw_next >= dur;
        let cur_t = if clip.looping && dur > 1e-5 {
            let wrapped = raw_next % dur;
            if wrapped < prev_t {
                self.fired_slash_cues.clear();
                self.hit_targets.clear();
            }
            wrapped
        } else {
            raw_next.min(dur)
        };
        self.elapsed = cur_t;

        out.root_delta = clip
            .root_motion
            .extract_delta(prev_t, cur_t, clip.fps, self.facing_x, dur, clip.looping);

        let sample = clip.sample_at_time(cur_t);
        out.active_boxes = sample.boxes;
        out.is_iframe = sample.is_iframe;
        out.is_cancelable = sample.is_cancelable;
        out.is_parrying = sample.is_parrying;

        if let Some(skel) = clip
            .skeleton_id
            .as_deref()
            .and_then(|sid| skeletons.iter_mut().find(|s| s.id == sid))
        {
            for &(bi, ang) in &sample.bone_angles {
                if let Some(b) = skel.bones.get_mut(bi) {
                    b.local_angle_rad = ang;
                }
            }
        }

        self.afterimage_accum += dt.max(0.0);
        for cue in &clip.vfx_cues {
            if !cue.is_active_at(sample.frame) {
                continue;
            }
            match &cue.kind {
                ActionVfxKind::SlashRibbon {
                    inner_radius,
                    outer_radius,
                    start_rad,
                    end_rad,
                    color,
                    bone_idx,
                } => {
                    if self.fired_slash_cues.insert(cue.id.clone()) {
                        out.slash_spawns.push(SlashRibbonSpawnCmd2d {
                            cue_id: cue.id.clone(),
                            inner_radius: *inner_radius,
                            outer_radius: *outer_radius,
                            start_rad: *start_rad,
                            end_rad: *end_rad,
                            color: *color,
                            bone_idx: *bone_idx,
                        });
                        out.cues_fired += 1;
                    }
                }
                ActionVfxKind::Afterimage {
                    interval_sec,
                    tint,
                    max_age,
                } => {
                    let step_int = interval_sec.max(0.01);
                    if self.afterimage_accum >= step_int || prev_t <= 1e-6 {
                        self.afterimage_accum = 0.0;
                        out.afterimages.push(AfterimageSpawnCmd2d {
                            tint: *tint,
                            max_age: *max_age,
                        });
                        out.cues_fired += 1;
                    }
                }
                ActionVfxKind::WeaponTrail {
                    bone_idx,
                    width,
                    color,
                    max_points,
                } => {
                    out.trail_samples.push(WeaponTrailSampleCmd2d {
                        bone_idx: *bone_idx,
                        width: *width,
                        color: *color,
                        max_points: *max_points,
                    });
                }
            }
        }

        if finished {
            self.active_clip = None;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render2d::skeleton2d::Bone2d;

    fn sample_dash_clip() -> ActionTimelineClip2d {
        ActionTimelineClip2d {
            id: "dash_slash".into(),
            skeleton_id: Some("hero_rig".into()),
            fps: 20.0,
            total_frames: 10,
            looping: false,
            box_tracks: vec![CombatBoxTrack2d {
                id: "blade".into(),
                kind: CombatBoxKind::Hitbox,
                keyframes: vec![
                    BoxKeyframe2d {
                        frame: 0,
                        active: false,
                        offset: [0.4, 0.0],
                        size: [0.8, 0.8],
                        damage: 0,
                        knockback: 0.0,
                        hitstop_sec: 0.0,
                        posture_damage: 0.0,
                    },
                    BoxKeyframe2d {
                        frame: 4,
                        active: true,
                        offset: [0.8, 0.0],
                        size: [1.4, 1.0],
                        damage: 28,
                        knockback: 0.9,
                        hitstop_sec: 0.06,
                        posture_damage: 20.0,
                    },
                    BoxKeyframe2d {
                        frame: 8,
                        active: true,
                        offset: [1.2, 0.0],
                        size: [1.8, 1.2],
                        damage: 28,
                        knockback: 0.9,
                        hitstop_sec: 0.06,
                        posture_damage: 20.0,
                    },
                    BoxKeyframe2d {
                        frame: 9,
                        active: false,
                        offset: [0.4, 0.0],
                        size: [0.8, 0.8],
                        damage: 0,
                        knockback: 0.0,
                        hitstop_sec: 0.0,
                        posture_damage: 0.0,
                    },
                ],
            }],
            bone_tracks: vec![BonePoseTrack2d {
                bone_idx: 0,
                keyframes: vec![
                    BonePoseKey2d {
                        frame: 0,
                        angle_rad: -0.6,
                    },
                    BonePoseKey2d {
                        frame: 6,
                        angle_rad: 0.6,
                    },
                ],
            }],
            root_motion: RootMotionTrack2d {
                keyframes: vec![
                    RootMotionKey2d {
                        frame: 0,
                        pos: [0.0, 0.0],
                    },
                    RootMotionKey2d {
                        frame: 4,
                        pos: [1.2, 0.0],
                    },
                    RootMotionKey2d {
                        frame: 10,
                        pos: [2.4, 0.0],
                    },
                ],
            },
            vfx_cues: vec![
                ActionVfxCue2d {
                    id: "dash_ghost".into(),
                    start_frame: 1,
                    end_frame: 6,
                    kind: ActionVfxKind::Afterimage {
                        interval_sec: 0.05,
                        tint: [0.3, 0.8, 1.0, 0.6],
                        max_age: 0.25,
                    },
                },
                ActionVfxCue2d {
                    id: "blade_arc".into(),
                    start_frame: 4,
                    end_frame: 7,
                    kind: ActionVfxKind::SlashRibbon {
                        inner_radius: 0.5,
                        outer_radius: 1.8,
                        start_rad: -0.9,
                        end_rad: 0.9,
                        color: [1.0, 0.7, 0.2, 0.95],
                        bone_idx: Some(0),
                    },
                },
                ActionVfxCue2d {
                    id: "tip_trail".into(),
                    start_frame: 2,
                    end_frame: 8,
                    kind: ActionVfxKind::WeaponTrail {
                        bone_idx: 0,
                        width: 0.15,
                        color: [0.95, 0.92, 0.4, 0.85],
                        max_points: 8,
                    },
                },
            ],
            iframe_ranges: vec![FrameWindow2d {
                start_frame: 1,
                end_frame: 4,
            }],
            cancel_ranges: vec![FrameWindow2d {
                start_frame: 7,
                end_frame: 10,
            }],
            parry_ranges: vec![],
        }
    }

    #[test]
    fn action_timeline_interpolates_boxes_root_motion_and_vfx() {
        let clip = sample_dash_clip();
        let s2 = clip.sample_at_frame(2);
        assert!(s2.boxes.is_empty());
        assert!(s2.is_iframe && !s2.is_cancelable);

        let s6 = clip.sample_at_frame(6);
        assert_eq!(s6.boxes.len(), 1);
        assert!((s6.boxes[0].offset[0] - 1.0).abs() < 1e-4);
        assert!((s6.boxes[0].size[0] - 1.6).abs() < 1e-4);

        let mut skels = vec![Skeleton2d {
            id: "hero_rig".into(),
            root_pos: [0.0, 0.0],
            bones: vec![Bone2d {
                name: "sword".into(),
                parent: None,
                local_pos: [0.0, 0.0],
                local_angle_rad: 0.0,
                length: 1.5,
                rest_pos: [0.0, 0.0],
                rest_angle_rad: 0.0,
                min_angle: None,
                max_angle: None,
            }],
        }];

        let mut player = ActionTimelinePlayer2d::default();
        player.play("dash_slash", 1.0);
        let mut total_dx = 0.0f32;
        let mut slash_count = 0usize;
        let mut after_count = 0usize;
        let mut trail_frames = 0usize;
        let mut active_hb_frames = 0usize;
        for _ in 0..12 {
            let res = player.step(0.05, std::slice::from_ref(&clip), &mut skels);
            total_dx += res.root_delta[0];
            slash_count += res.slash_spawns.len();
            after_count += res.afterimages.len();
            if !res.trail_samples.is_empty() {
                trail_frames += 1;
            }
            if !res.active_boxes.is_empty() {
                active_hb_frames += 1;
            }
        }
        assert!((total_dx - 2.4).abs() < 1e-3, "total_dx={total_dx}");
        assert_eq!(slash_count, 1);
        assert!(after_count >= 2);
        assert!(trail_frames >= 5);
        assert!(active_hb_frames >= 4);
        assert!(!player.is_playing());
    }
}
