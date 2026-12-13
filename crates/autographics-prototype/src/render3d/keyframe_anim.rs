//! W3-3 Procedural Hierarchical Keyframe Animation (linear / cubic Hermite tracks)
//! and Vertex Morph-Target mesh deformation.

use std::sync::Arc;

use glam::{EulerRot, Mat4, Quat, Vec3};

use crate::assets::ModelData;

use super::lighting_env::{InstancedLitBatch, InstancedLitItem, LightingEnvError};
use super::procedural::{generate_primitive, PrimitiveKind, PrimitiveSpec};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyframePreset {
    Clockwork,
    Diorama,
    Crystal,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyframeRigSpec {
    pub preset: KeyframePreset,
    pub position: [f32; 3],
    pub scale: f32,
    pub duration: f32,
    pub speed: f32,
    pub morph_weight: f32,
    pub playing: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyframeRigStats {
    pub preset: &'static str,
    pub clip_time: f32,
    pub morph_weight: f32,
    pub part_count: usize,
    pub vertex_count: usize,
}

fn hermite(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn eval_keyframe_scalar(keys: &[(f32, f32)], time: f32, duration: f32) -> f32 {
    if keys.is_empty() {
        return 0.0;
    }
    let t = if duration > 0.0 { time.rem_euclid(duration) } else { 0.0 };
    for w in keys.windows(2) {
        if t >= w[0].0 && t <= w[1].0 {
            let span = (w[1].0 - w[0].0).max(1e-5);
            let alpha = hermite((t - w[0].0) / span);
            return w[0].1 + (w[1].1 - w[0].1) * alpha;
        }
    }
    keys.last().map_or(0.0, |k| k.1)
}

#[derive(Clone)]
pub struct KeyframeRigState {
    pub spec: KeyframeRigSpec,
    part_model: Arc<ModelData>,
    part_key: (String, String),
    base_model: ModelData,
    base_positions: Vec<[f32; 3]>,
    morph_positions: Vec<[f32; 3]>,
    morph_mesh: Arc<ModelData>,
    morph_key: (String, String),
    morph_epoch: u64,
    last_built_morph: f32,
}

impl KeyframeRigState {
    pub fn new(spec: KeyframeRigSpec) -> Result<Self, LightingEnvError> {
        let part_model = Arc::new(
            generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_box()))
                .map_err(|_| LightingEnvError::Invalid("keyframe part box failed"))?,
        );
        let part_key = (part_model.source_sha256.clone(), part_model.meshes[0].name.clone());

        let sphere = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Sphere {
            radius: 0.75,
            width_segments: 24,
            height_segments: 16,
        }))
        .map_err(|_| LightingEnvError::Invalid("keyframe morph sphere failed"))?;
        let base_positions = sphere.meshes[0].positions.clone();

        // Morph target: faceted harmonic star/crystal silhouette shift from smooth sphere
        let morph_positions = base_positions
            .iter()
            .map(|&[x, y, z]| {
                let bulge = 1.0 + 0.42 * (x * 4.5).sin() * (y * 4.5).cos() + 0.25 * (z * 3.5).cos();
                [x * bulge, y * (1.25 - 0.15 * x.abs()), z * bulge]
            })
            .collect();

        let mut state = Self {
            spec,
            part_model,
            part_key,
            base_model: sphere.clone(),
            base_positions,
            morph_positions,
            morph_mesh: Arc::new(sphere),
            morph_key: (String::new(), String::new()),
            morph_epoch: 0,
            last_built_morph: -1.0,
        };
        state.rebuild_morph(0.0);
        Ok(state)
    }

    pub fn effective_morph(&self, elapsed: f32) -> f32 {
        if self.spec.playing {
            let phase = (elapsed * self.spec.speed * 1.4).sin() * 0.5 + 0.5;
            (self.spec.morph_weight * 0.5 + phase * 0.5).clamp(0.0, 1.0)
        } else {
            self.spec.morph_weight.clamp(0.0, 1.0)
        }
    }

    pub fn rebuild_morph(&mut self, elapsed: f32) {
        let w = self.effective_morph(elapsed);
        if (w - self.last_built_morph).abs() < 0.005 {
            return;
        }
        self.morph_epoch += 1;
        let positions: Vec<[f32; 3]> = self
            .base_positions
            .iter()
            .zip(&self.morph_positions)
            .map(|(a, b)| {
                [
                    a[0] + (b[0] - a[0]) * w,
                    a[1] + (b[1] - a[1]) * w,
                    a[2] + (b[2] - a[2]) * w,
                ]
            })
            .collect();
        let sha = format!("morph:{:016x}", self.morph_epoch);
        let mesh_name = self.base_model.meshes[0].name.clone();
        let mut model = self.base_model.clone();
        model.source_sha256 = sha.clone();
        model.meshes[0].positions = positions;
        self.morph_key = (sha, mesh_name);
        self.morph_mesh = Arc::new(model);
        self.last_built_morph = w;
    }

    pub fn model_uploads(&self) -> [((String, String), &Arc<ModelData>); 2] {
        [
            (self.part_key.clone(), &self.part_model),
            (self.morph_key.clone(), &self.morph_mesh),
        ]
    }

    pub fn render_batches(&self, elapsed: f32) -> Result<Vec<InstancedLitBatch>, LightingEnvError> {
        let clip_t = if self.spec.playing { elapsed * self.spec.speed } else { 0.0 };
        let dur = self.spec.duration;
        let root_pos = Vec3::from_array(self.spec.position);
        let s = self.spec.scale;

        let spin_keys = [
            (0.0, 0.0),
            (dur * 0.25, std::f32::consts::FRAC_PI_2),
            (dur * 0.5, std::f32::consts::PI),
            (dur * 0.75, std::f32::consts::PI * 1.5),
            (dur, std::f32::consts::TAU),
        ];
        let swing_keys = [
            (0.0, -0.55),
            (dur * 0.5, 0.55),
            (dur, -0.55),
        ];
        let lift_keys = [
            (0.0, 0.0),
            (dur * 0.5, 0.65),
            (dur, 0.0),
        ];

        let angle = eval_keyframe_scalar(&spin_keys, clip_t, dur);
        let swing = eval_keyframe_scalar(&swing_keys, clip_t, dur);
        let lift = eval_keyframe_scalar(&lift_keys, clip_t, dur);

        let base_rot = Quat::from_euler(EulerRot::YXZ, angle, 0.0, 0.0);
        let mut part_items = Vec::new();
        // Hierarchical diorama base + rotating carousel arms + bobbing satellites
        part_items.push(InstancedLitItem {
            model: Mat4::from_scale_rotation_translation(
                Vec3::new(3.2 * s, 0.35 * s, 3.2 * s),
                base_rot,
                root_pos + Vec3::new(0.0, 0.18 * s, 0.0),
            ),
            color: [0.24, 0.28, 0.36, 1.0],
            metallic: 0.35,
            roughness: 0.48,
            normal_scale: 1.0,
            emissive: [0.02; 3],
            ..Default::default()
        });
        for idx in 0..6 {
            let spoke_angle = angle + (idx as f32) * (std::f32::consts::TAU / 6.0);
            let local_arm = Quat::from_rotation_y(spoke_angle) * Vec3::new(1.55 * s, (0.9 + lift * 0.4) * s, 0.0);
            let arm_rot = Quat::from_euler(EulerRot::YXZ, spoke_angle, swing * 0.35, 0.0);
            part_items.push(InstancedLitItem {
                model: Mat4::from_scale_rotation_translation(
                    Vec3::new(0.45 * s, 0.85 * s, 0.45 * s),
                    arm_rot,
                    root_pos + local_arm,
                ),
                color: [
                    0.35 + 0.55 * (idx as f32 / 5.0),
                    0.75 - 0.3 * (idx as f32 / 5.0),
                    0.92,
                    1.0,
                ],
                metallic: 0.45,
                roughness: 0.32,
                normal_scale: 1.0,
                emissive: [0.08, 0.12, 0.18],
                ..Default::default()
            });
        }

        let morph_items = vec![InstancedLitItem {
            model: Mat4::from_scale_rotation_translation(
                Vec3::splat(s),
                base_rot,
                root_pos + Vec3::new(0.0, (1.55 + lift * 0.35) * s, 0.0),
            ),
            color: [0.95, 0.65, 0.28, 1.0],
            metallic: 0.65,
            roughness: 0.24,
            normal_scale: 1.0,
            emissive: [0.16, 0.09, 0.04],
            ..Default::default()
        }];

        Ok(vec![
            InstancedLitBatch::admit(self.part_key.clone(), part_items)?,
            InstancedLitBatch::admit(self.morph_key.clone(), morph_items)?,
        ])
    }

    pub fn stats(&self, elapsed: f32) -> KeyframeRigStats {
        KeyframeRigStats {
            preset: match self.spec.preset {
                KeyframePreset::Clockwork => "clockwork",
                KeyframePreset::Diorama => "diorama",
                KeyframePreset::Crystal => "crystal",
            },
            clip_time: if self.spec.playing { elapsed * self.spec.speed } else { 0.0 },
            morph_weight: self.effective_morph(elapsed),
            part_count: 8,
            vertex_count: self.base_positions.len(),
        }
    }
}
