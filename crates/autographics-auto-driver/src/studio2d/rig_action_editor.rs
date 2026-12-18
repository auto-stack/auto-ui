//! Studio 9.5 Rigging, 4-Bone Skin Weighting, IK Stack & Frame-Data Action Timeline Editor (`D-2D-63`..`D-2D-67`).

use std::fs;
use std::path::Path;

use agp::gameplay2d::{
    ActionFrameSample2d, ActionTimelineClip2d, ActionVfxCue2d, ActionVfxKind, BonePoseKey2d,
    BonePoseTrack2d, BoxKeyframe2d, CombatBoxKind, CombatBoxTrack2d, RootMotionKey2d,
    RootMotionTrack2d,
};
use agp::render2d::skeleton2d::{
    Bone2d, IkConstraint2d, IkConstraintKind, IkConstraintStack2d, Skeleton2d, SkinVertex4d,
    SkinnedMeshAsset2d,
};
use agp::render2d::tileset::resolve_safe_relative;

use crate::window2d::Game2dProjectDoc;

/// Interactive Rig & Frame-Data Action workbench state embedded inside `Studio2dSession`.
#[derive(Clone, Debug)]
pub struct RigActionEditor2d {
    pub skeletons: Vec<Skeleton2d>,
    pub ik_stacks: Vec<IkConstraintStack2d>,
    pub skinned_meshes: Vec<SkinnedMeshAsset2d>,
    pub action_clips: Vec<ActionTimelineClip2d>,
    pub active_skeleton_id: Option<String>,
    pub active_mesh_id: Option<String>,
    pub active_clip_id: Option<String>,
    pub focus_bone_idx: usize,
    pub scrub_frame: usize,
    pub last_ik_err: f32,
    pub saved_files: Vec<String>,
    pub show_weight_heatmap: bool,
    pub show_root_motion_path: bool,
    pub show_vfx_preview: bool,
}

impl Default for RigActionEditor2d {
    fn default() -> Self {
        Self {
            skeletons: Vec::new(),
            ik_stacks: Vec::new(),
            skinned_meshes: Vec::new(),
            action_clips: Vec::new(),
            active_skeleton_id: None,
            active_mesh_id: None,
            active_clip_id: None,
            focus_bone_idx: 0,
            scrub_frame: 0,
            last_ik_err: 0.0,
            saved_files: Vec::new(),
            show_weight_heatmap: true,
            show_root_motion_path: true,
            show_vfx_preview: true,
        }
    }
}

impl RigActionEditor2d {
    pub fn load_from_project_doc(&mut self, doc: &Game2dProjectDoc) {
        self.skeletons = doc.skeletons.clone();
        self.ik_stacks = doc.ik_stacks.clone();
        self.skinned_meshes = doc
            .skinned_meshes
            .iter()
            .map(|m| {
                let skel_opt = self.skeletons.iter().find(|s| s.id == m.skeleton_id);
                if let (Some(grid), Some(skel)) = (&m.auto_grid, skel_opt) {
                    SkinnedMeshAsset2d::from_subdivided_quad(
                        &m.id,
                        &m.skeleton_id,
                        m.atlas.clone(),
                        grid.origin,
                        grid.size,
                        grid.cols,
                        grid.rows,
                        grid.uv_rect,
                        skel,
                        grid.falloff,
                    )
                } else if let (Some(poly), Some(skel)) = (&m.auto_polygon, skel_opt) {
                    SkinnedMeshAsset2d::from_polygon_auto(
                        &m.id,
                        &m.skeleton_id,
                        m.atlas.clone(),
                        &poly.outline,
                        poly.uv_bounds,
                        skel,
                        poly.falloff,
                    )
                } else {
                    let bind = skel_opt.map_or_else(Vec::new, |s| s.world_poses());
                    SkinnedMeshAsset2d {
                        id: m.id.clone(),
                        skeleton_id: m.skeleton_id.clone(),
                        atlas: m.atlas.clone(),
                        vertices: m
                            .vertices
                            .iter()
                            .map(|v| {
                                SkinVertex4d::from_slices(
                                    v.rest_pos,
                                    v.uv,
                                    v.color,
                                    &v.bone_indices,
                                    &v.weights,
                                )
                            })
                            .collect(),
                        indices: m.indices.clone(),
                        bind_poses: bind,
                    }
                }
            })
            .collect();
        self.action_clips = doc.action_clips.clone();
        self.active_skeleton_id = self.skeletons.first().map(|s| s.id.clone());
        self.active_mesh_id = self.skinned_meshes.first().map(|m| m.id.clone());
        self.active_clip_id = self.action_clips.first().map(|c| c.id.clone());
        self.focus_bone_idx = 0;
        self.scrub_frame = 0;
        self.last_ik_err = 0.0;
    }

    pub fn ensure_default_rig(&mut self, origin: [f32; 2]) {
        if self.skeletons.is_empty() {
            let skel = Skeleton2d {
                id: "hero_rig".into(),
                root_pos: origin,
                bones: vec![
                    Bone2d {
                        name: "upper_arm".into(),
                        parent: None,
                        local_pos: [0.0, 0.0],
                        local_angle_rad: -0.25,
                        length: 1.1,
                        rest_pos: [0.0, 0.0],
                        rest_angle_rad: -0.25,
                        min_angle: Some(-1.4),
                        max_angle: Some(1.4),
                    },
                    Bone2d {
                        name: "forearm".into(),
                        parent: Some(0),
                        local_pos: [1.1, 0.0],
                        local_angle_rad: 0.35,
                        length: 0.95,
                        rest_pos: [1.1, 0.0],
                        rest_angle_rad: 0.35,
                        min_angle: Some(-1.3),
                        max_angle: Some(1.3),
                    },
                ],
            };
            self.skeletons.push(skel);
        }
        if self.active_skeleton_id.is_none() {
            self.active_skeleton_id = self.skeletons.first().map(|s| s.id.clone());
        }
        if self.action_clips.is_empty() {
            let skel_id = self.active_skeleton_id.clone();
            self.action_clips.push(ActionTimelineClip2d {
                id: "slash_combo".into(),
                skeleton_id: skel_id,
                fps: 20.0,
                total_frames: 12,
                looping: false,
                box_tracks: vec![CombatBoxTrack2d {
                    id: "blade_hb".into(),
                    kind: CombatBoxKind::Hitbox,
                    keyframes: vec![BoxKeyframe2d {
                        frame: 4,
                        active: true,
                        offset: [0.9, 0.0],
                        size: [1.4, 1.0],
                        damage: 25,
                        knockback: 0.6,
                        hitstop_sec: 0.05,
                        posture_damage: 18.0,
                    }],
                }],
                bone_tracks: Vec::new(),
                root_motion: RootMotionTrack2d {
                    keyframes: vec![
                        RootMotionKey2d {
                            frame: 0,
                            pos: [0.0, 0.0],
                        },
                        RootMotionKey2d {
                            frame: 10,
                            pos: [1.6, 0.0],
                        },
                    ],
                },
                vfx_cues: vec![ActionVfxCue2d {
                    id: "blade_arc".into(),
                    start_frame: 4,
                    end_frame: 8,
                    kind: ActionVfxKind::SlashRibbon {
                        inner_radius: 0.5,
                        outer_radius: 1.5,
                        start_rad: -0.9,
                        end_rad: 0.9,
                        color: [1.0, 0.72, 0.25, 0.92],
                        bone_idx: Some(1),
                    },
                }],
                iframe_ranges: Vec::new(),
                cancel_ranges: Vec::new(),
                parry_ranges: Vec::new(),
            });
        }
        if self.active_clip_id.is_none() {
            self.active_clip_id = self.action_clips.first().map(|c| c.id.clone());
        }
    }

    pub fn active_skeleton(&self) -> Option<&Skeleton2d> {
        let id = self.active_skeleton_id.as_deref()?;
        self.skeletons.iter().find(|s| s.id == id).or_else(|| self.skeletons.first())
    }

    pub fn active_mesh(&self) -> Option<&SkinnedMeshAsset2d> {
        let id = self.active_mesh_id.as_deref()?;
        self.skinned_meshes
            .iter()
            .find(|m| m.id == id)
            .or_else(|| self.skinned_meshes.first())
    }

    pub fn active_clip(&self) -> Option<&ActionTimelineClip2d> {
        let id = self.active_clip_id.as_deref()?;
        self.action_clips
            .iter()
            .find(|c| c.id == id)
            .or_else(|| self.action_clips.first())
    }

    fn ensure_clip_mut(&mut self, clip_id: &str) -> &mut ActionTimelineClip2d {
        if let Some(pos) = self.action_clips.iter().position(|c| c.id == clip_id) {
            self.active_clip_id = Some(clip_id.to_string());
            return &mut self.action_clips[pos];
        }
        let skel_id = self.active_skeleton_id.clone();
        self.action_clips.push(ActionTimelineClip2d {
            id: clip_id.to_string(),
            skeleton_id: skel_id,
            fps: 20.0,
            total_frames: 16,
            looping: false,
            box_tracks: Vec::new(),
            bone_tracks: Vec::new(),
            root_motion: RootMotionTrack2d::default(),
            vfx_cues: Vec::new(),
            iframe_ranges: Vec::new(),
            cancel_ranges: Vec::new(),
            parry_ranges: Vec::new(),
        });
        self.active_clip_id = Some(clip_id.to_string());
        self.action_clips.last_mut().expect("just pushed")
    }

    pub fn build_auto_mesh(
        &mut self,
        mesh_id: &str,
        skeleton_id: &str,
        origin: [f32; 2],
        size: [f32; 2],
        cols: usize,
        rows: usize,
        falloff: f32,
    ) -> Result<usize, String> {
        let Some(skel) = self.skeletons.iter().find(|s| s.id == skeleton_id).cloned() else {
            return Err(format!("rig editor: unknown skeleton '{skeleton_id}'"));
        };
        let asset = SkinnedMeshAsset2d::from_subdivided_quad(
            mesh_id,
            skeleton_id,
            None,
            origin,
            size,
            cols,
            rows,
            [0.0, 0.0, 1.0, 1.0],
            &skel,
            falloff,
        );
        let vert_count = asset.vertices.len();
        if let Some(existing) = self.skinned_meshes.iter_mut().find(|m| m.id == mesh_id) {
            *existing = asset;
        } else {
            self.skinned_meshes.push(asset);
        }
        self.active_skeleton_id = Some(skeleton_id.to_string());
        self.active_mesh_id = Some(mesh_id.to_string());
        Ok(vert_count)
    }

    pub fn paint_weight(
        &mut self,
        mesh_id: Option<&str>,
        vert_idx: usize,
        bone_idx: usize,
        target_weight: f32,
    ) -> Result<(), String> {
        let target_id = mesh_id
            .map(ToString::to_string)
            .or_else(|| self.active_mesh_id.clone())
            .ok_or_else(|| "rig editor: no active skinned mesh".to_string())?;
        let Some(mesh) = self.skinned_meshes.iter_mut().find(|m| m.id == target_id) else {
            return Err(format!("rig editor: unknown skinned mesh '{target_id}'"));
        };
        mesh.paint_weight(vert_idx, bone_idx, target_weight)?;
        self.focus_bone_idx = bone_idx;
        Ok(())
    }

    pub fn add_ik_constraint(&mut self, skeleton_id: &str, constraint: IkConstraint2d) -> usize {
        self.active_skeleton_id = Some(skeleton_id.to_string());
        if let Some(stack) = self
            .ik_stacks
            .iter_mut()
            .find(|s| s.skeleton_id == skeleton_id)
        {
            if let Some(ex) = stack
                .constraints
                .iter_mut()
                .find(|c| c.id == constraint.id)
            {
                *ex = constraint;
            } else {
                stack.constraints.push(constraint);
            }
            stack.constraints.len()
        } else {
            self.ik_stacks.push(IkConstraintStack2d {
                skeleton_id: skeleton_id.to_string(),
                enabled: true,
                strength: 1.0,
                constraints: vec![constraint],
            });
            1
        }
    }

    pub fn solve_ik(
        &mut self,
        skeleton_id: Option<&str>,
        constraint_id: Option<&str>,
        target: Option<[f32; 2]>,
        weight: Option<f32>,
    ) -> f32 {
        let sid = skeleton_id
            .map(ToString::to_string)
            .or_else(|| self.active_skeleton_id.clone())
            .unwrap_or_default();
        if let (Some(cid), Some(tgt)) = (constraint_id, target) {
            for stack in &mut self.ik_stacks {
                if sid.is_empty() || stack.skeleton_id == sid {
                    stack.set_target(cid, tgt, weight);
                }
            }
        }
        let mut max_err = 0.0f32;
        for stack in &self.ik_stacks {
            if !sid.is_empty() && stack.skeleton_id != sid {
                continue;
            }
            if let Some(skel) = self
                .skeletons
                .iter_mut()
                .find(|s| s.id == stack.skeleton_id)
            {
                max_err = max_err.max(stack.evaluate(skel));
            }
        }
        self.last_ik_err = max_err;
        max_err
    }

    pub fn add_box_key(
        &mut self,
        clip_id: &str,
        track_id: &str,
        kind: CombatBoxKind,
        key: BoxKeyframe2d,
    ) -> usize {
        let frame = key.frame;
        let clip = self.ensure_clip_mut(clip_id);
        if frame > clip.total_frames {
            clip.total_frames = frame;
        }
        if let Some(tr) = clip.box_tracks.iter_mut().find(|t| t.id == track_id) {
            tr.kind = kind;
            if let Some(ex) = tr.keyframes.iter_mut().find(|k| k.frame == key.frame) {
                *ex = key;
            } else {
                tr.keyframes.push(key);
                tr.sort_keys();
            }
            tr.keyframes.len()
        } else {
            clip.box_tracks.push(CombatBoxTrack2d {
                id: track_id.to_string(),
                kind,
                keyframes: vec![key],
            });
            1
        }
    }

    pub fn add_bone_key(&mut self, clip_id: &str, bone_idx: usize, key: BonePoseKey2d) -> usize {
        let frame = key.frame;
        let clip = self.ensure_clip_mut(clip_id);
        if frame > clip.total_frames {
            clip.total_frames = frame;
        }
        if let Some(tr) = clip.bone_tracks.iter_mut().find(|t| t.bone_idx == bone_idx) {
            if let Some(ex) = tr.keyframes.iter_mut().find(|k| k.frame == key.frame) {
                *ex = key;
            } else {
                tr.keyframes.push(key);
                tr.keyframes.sort_by_key(|k| k.frame);
            }
            tr.keyframes.len()
        } else {
            clip.bone_tracks.push(BonePoseTrack2d {
                bone_idx,
                keyframes: vec![key],
            });
            1
        }
    }

    pub fn add_root_motion_key(&mut self, clip_id: &str, key: RootMotionKey2d) -> usize {
        let frame = key.frame;
        let clip = self.ensure_clip_mut(clip_id);
        if frame > clip.total_frames {
            clip.total_frames = frame;
        }
        if let Some(ex) = clip
            .root_motion
            .keyframes
            .iter_mut()
            .find(|k| k.frame == key.frame)
        {
            *ex = key;
        } else {
            clip.root_motion.keyframes.push(key);
            clip.root_motion.keyframes.sort_by_key(|k| k.frame);
        }
        clip.root_motion.keyframes.len()
    }

    pub fn add_vfx_cue(&mut self, clip_id: &str, cue: ActionVfxCue2d) -> usize {
        let end_f = cue.end_frame;
        let clip = self.ensure_clip_mut(clip_id);
        if end_f > clip.total_frames {
            clip.total_frames = end_f;
        }
        if let Some(ex) = clip.vfx_cues.iter_mut().find(|c| c.id == cue.id) {
            *ex = cue;
        } else {
            clip.vfx_cues.push(cue);
        }
        clip.vfx_cues.len()
    }

    pub fn scrub_frame(&mut self, clip_id: Option<&str>, frame: usize) -> ActionFrameSample2d {
        if let Some(cid) = clip_id {
            self.active_clip_id = Some(cid.to_string());
        }
        self.scrub_frame = frame;
        let sample = self.current_sample();
        if let Some(skel_id) = self
            .active_clip()
            .and_then(|c| c.skeleton_id.clone())
            .or_else(|| self.active_skeleton_id.clone())
        {
            if let Some(skel) = self.skeletons.iter_mut().find(|s| s.id == skel_id) {
                for &(bi, ang) in &sample.bone_angles {
                    if let Some(b) = skel.bones.get_mut(bi) {
                        b.local_angle_rad = ang;
                    }
                }
            }
            if !sample.bone_angles.is_empty() {
                self.solve_ik(Some(&skel_id), None, None, None);
            }
        }
        sample
    }

    pub fn current_sample(&self) -> ActionFrameSample2d {
        self.active_clip()
            .map_or_else(ActionFrameSample2d::default, |c| c.sample_at_frame(self.scrub_frame))
    }

    pub fn total_ik_constraints(&self) -> usize {
        self.ik_stacks.iter().map(|s| s.constraints.len()).sum()
    }

    pub fn save_clip_json(&mut self, work_dir: &Path, rel_path: &str) -> Result<(), String> {
        let clip = self
            .active_clip()
            .cloned()
            .ok_or_else(|| "rig editor: no active action clip to save".to_string())?;
        let out = resolve_safe_relative(work_dir, rel_path)?;
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let json = serde_json::to_vec_pretty(&clip)
            .map_err(|e| format!("serialize action clip: {e}"))?;
        fs::write(&out, json).map_err(|e| format!("write {}: {e}", out.display()))?;
        if !self.saved_files.iter().any(|s| s == rel_path) {
            self.saved_files.push(rel_path.to_string());
        }
        Ok(())
    }

    pub fn quick_add_demo_ik(&mut self) {
        let sid = self
            .active_skeleton_id
            .clone()
            .unwrap_or_else(|| "hero_rig".into());
        let target = self
            .active_skeleton()
            .and_then(|s| s.end_effector(s.bones.len().saturating_sub(1)))
            .map(|p| [p[0] + 0.2, p[1] - 0.25])
            .unwrap_or([2.0, 2.0]);
        let bone_len = self.active_skeleton().map_or(0, |s| s.bones.len());
        let kind = if bone_len >= 2 {
            IkConstraintKind::TwoBone {
                upper_idx: 0,
                lower_idx: 1,
                bend_sign: 1.0,
            }
        } else {
            IkConstraintKind::LookAt { bone_idx: 0 }
        };
        let idx = self.total_ik_constraints() + 1;
        let id = format!("ik_{idx}");
        self.add_ik_constraint(
            &sid,
            IkConstraint2d {
                id,
                kind,
                target,
                enabled: true,
                weight: 1.0,
                respect_limits: true,
            },
        );
        self.solve_ik(Some(&sid), None, None, None);
    }
}
