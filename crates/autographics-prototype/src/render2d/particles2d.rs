//! Deterministic CPU-simulated 2D particle emitter (`Rain`, `Snow`, `Petals`,
//! `Fireflies`, `SoilBurst`, `WaterSplash`) emitting [`SpriteFxCmd`] quads.

use serde::{Deserialize, Serialize};

use super::sprite_fx::{SpriteBlendMode, SpriteEffect, SpriteFxCmd};
use crate::renderer::sprite::frame_uv;

/// Ready-to-use environmental and gameplay particle presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParticlePreset {
    Rain,
    Snow,
    Petals,
    Fireflies,
    SoilBurst,
    WaterSplash,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParticleEmitterConfig {
    pub atlas: String,
    pub rect: [u32; 4],
    pub origin: [f32; 2],
    #[serde(default)]
    pub box_extents: [f32; 2],
    pub rate: f32,
    pub max_particles: usize,
    pub lifetime_range: [f32; 2],
    pub vel_min: [f32; 2],
    pub vel_max: [f32; 2],
    pub gravity: [f32; 2],
    pub size_range: [f32; 2],
    pub color_start: [f32; 4],
    pub color_end: [f32; 4],
    #[serde(default)]
    pub blend_mode: SpriteBlendMode,
    #[serde(default)]
    pub sway_amp: f32,
    #[serde(default)]
    pub sway_freq: f32,
    #[serde(default)]
    pub spin_speed: f32,
    #[serde(default)]
    pub seed: u64,
}

impl ParticleEmitterConfig {
    pub fn preset(
        preset: ParticlePreset,
        atlas: impl Into<String>,
        rect: [u32; 4],
        origin: [f32; 2],
    ) -> Self {
        let atlas = atlas.into();
        match preset {
            ParticlePreset::Rain => Self {
                atlas,
                rect,
                origin,
                box_extents: [10.0, 4.0],
                rate: 48.0,
                max_particles: 256,
                lifetime_range: [0.55, 0.95],
                vel_min: [-1.8, 11.0],
                vel_max: [-1.2, 14.5],
                gravity: [0.0, 2.0],
                size_range: [0.14, 0.28],
                color_start: [0.65, 0.80, 1.0, 0.72],
                color_end: [0.55, 0.72, 0.96, 0.25],
                blend_mode: SpriteBlendMode::Alpha,
                sway_amp: 0.0,
                sway_freq: 0.0,
                spin_speed: 0.0,
                seed: 0x5241_494E_0001,
            },
            ParticlePreset::Snow => Self {
                atlas,
                rect,
                origin,
                box_extents: [10.0, 5.0],
                rate: 22.0,
                max_particles: 180,
                lifetime_range: [2.2, 3.8],
                vel_min: [-0.4, 1.1],
                vel_max: [0.4, 1.8],
                gravity: [0.0, 0.05],
                size_range: [0.16, 0.14],
                color_start: [0.96, 0.98, 1.0, 0.90],
                color_end: [0.92, 0.96, 1.0, 0.10],
                blend_mode: SpriteBlendMode::Alpha,
                sway_amp: 0.8,
                sway_freq: 2.3,
                spin_speed: 1.2,
                seed: 0x534E_4F57_0002,
            },
            ParticlePreset::Petals => Self {
                atlas,
                rect,
                origin,
                box_extents: [9.0, 5.0],
                rate: 8.0,
                max_particles: 96,
                lifetime_range: [2.6, 4.2],
                vel_min: [-0.9, 0.7],
                vel_max: [-0.2, 1.2],
                gravity: [0.0, 0.08],
                size_range: [0.24, 0.20],
                color_start: [1.0, 0.78, 0.84, 0.92],
                color_end: [1.0, 0.72, 0.80, 0.15],
                blend_mode: SpriteBlendMode::Alpha,
                sway_amp: 1.1,
                sway_freq: 2.6,
                spin_speed: 2.4,
                seed: 0x5045_5441_0003,
            },
            ParticlePreset::Fireflies => Self {
                atlas,
                rect,
                origin,
                box_extents: [5.0, 3.5],
                rate: 6.0,
                max_particles: 64,
                lifetime_range: [2.0, 3.4],
                vel_min: [-0.45, -0.45],
                vel_max: [0.45, 0.45],
                gravity: [0.0, 0.0],
                size_range: [0.18, 0.34],
                color_start: [0.85, 1.0, 0.45, 0.95],
                color_end: [0.55, 0.95, 0.30, 0.08],
                blend_mode: SpriteBlendMode::Additive,
                sway_amp: 0.9,
                sway_freq: 3.1,
                spin_speed: 0.0,
                seed: 0x4649_5245_0004,
            },
            ParticlePreset::SoilBurst => Self {
                atlas,
                rect,
                origin,
                box_extents: [0.25, 0.15],
                rate: 0.0,
                max_particles: 48,
                lifetime_range: [0.28, 0.52],
                vel_min: [-2.2, -3.4],
                vel_max: [2.2, -1.2],
                gravity: [0.0, 12.0],
                size_range: [0.22, 0.09],
                color_start: [0.56, 0.36, 0.22, 1.0],
                color_end: [0.42, 0.26, 0.16, 0.10],
                blend_mode: SpriteBlendMode::Alpha,
                sway_amp: 0.0,
                sway_freq: 0.0,
                spin_speed: 4.5,
                seed: 0x534F_494C_0005,
            },
            ParticlePreset::WaterSplash => Self {
                atlas,
                rect,
                origin,
                box_extents: [0.30, 0.15],
                rate: 0.0,
                max_particles: 48,
                lifetime_range: [0.30, 0.55],
                vel_min: [-2.0, -3.0],
                vel_max: [2.0, -0.9],
                gravity: [0.0, 10.0],
                size_range: [0.20, 0.10],
                color_start: [0.62, 0.88, 1.0, 0.95],
                color_end: [0.85, 0.96, 1.0, 0.05],
                blend_mode: SpriteBlendMode::Additive,
                sway_amp: 0.0,
                sway_freq: 0.0,
                spin_speed: 0.0,
                seed: 0x5741_5452_0006,
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct Particle2d {
    pub pos: [f32; 2],
    pub vel: [f32; 2],
    pub age: f32,
    pub max_age: f32,
    pub rot: f32,
    pub phase: f32,
}

#[derive(Clone, Debug)]
pub struct ParticleEmitter2d {
    pub config: ParticleEmitterConfig,
    pub enabled: bool,
    particles: Vec<Particle2d>,
    emit_accum: f32,
    rng_state: u64,
}

impl ParticleEmitter2d {
    pub fn new(config: ParticleEmitterConfig) -> Self {
        let seed = if config.seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            config.seed
        };
        Self {
            config,
            enabled: true,
            particles: Vec::new(),
            emit_accum: 0.0,
            rng_state: seed,
        }
    }

    pub fn active_count(&self) -> usize {
        self.particles.len()
    }

    pub fn particles(&self) -> &[Particle2d] {
        &self.particles
    }

    fn next_f32(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        ((x >> 40) as f32) / 16_777_216.0
    }

    fn rand_range(&mut self, lo: f32, hi: f32) -> f32 {
        let lo_v = lo.min(hi);
        let hi_v = lo.max(hi);
        lo_v + (hi_v - lo_v) * self.next_f32()
    }

    pub fn burst(&mut self, count: usize) {
        for _ in 0..count {
            if self.particles.len() >= self.config.max_particles {
                break;
            }
            self.spawn_one();
        }
    }

    fn spawn_one(&mut self) {
        let ox = self.config.origin[0]
            + self.rand_range(-self.config.box_extents[0], self.config.box_extents[0]);
        let oy = self.config.origin[1]
            + self.rand_range(-self.config.box_extents[1], self.config.box_extents[1]);
        let vx = self.rand_range(self.config.vel_min[0], self.config.vel_max[0]);
        let vy = self.rand_range(self.config.vel_min[1], self.config.vel_max[1]);
        let max_age =
            self.rand_range(self.config.lifetime_range[0], self.config.lifetime_range[1]).max(0.05);
        let phase = self.rand_range(0.0, std::f32::consts::TAU);
        self.particles.push(Particle2d {
            pos: [ox, oy],
            vel: [vx, vy],
            age: 0.0,
            max_age,
            rot: phase * 0.25,
            phase,
        });
    }

    pub fn step(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.min(0.1);
        for p in &mut self.particles {
            p.age += dt;
            p.vel[0] += self.config.gravity[0] * dt;
            p.vel[1] += self.config.gravity[1] * dt;
            let sway_vx = if self.config.sway_amp != 0.0 {
                (p.age * self.config.sway_freq + p.phase).sin() * self.config.sway_amp
            } else {
                0.0
            };
            p.pos[0] += (p.vel[0] + sway_vx) * dt;
            p.pos[1] += p.vel[1] * dt;
            p.rot += self.config.spin_speed * dt;
        }
        self.particles.retain(|p| p.age < p.max_age);

        if self.enabled && self.config.rate > 0.0 {
            self.emit_accum += self.config.rate * dt;
            let to_spawn = self.emit_accum.floor() as usize;
            self.emit_accum -= to_spawn as f32;
            for _ in 0..to_spawn {
                if self.particles.len() >= self.config.max_particles {
                    break;
                }
                self.spawn_one();
            }
        }
    }

    pub fn emit_cmds(&self, atlas_dims: [u32; 2]) -> Result<Vec<SpriteFxCmd>, String> {
        let uv = frame_uv(self.config.rect, atlas_dims[0], atlas_dims[1], false)?;
        let mut out = Vec::with_capacity(self.particles.len());
        for p in &self.particles {
            let t = (p.age / p.max_age).clamp(0.0, 1.0);
            let s = self.config.size_range[0] + (self.config.size_range[1] - self.config.size_range[0]) * t;
            let c0 = self.config.color_start;
            let c1 = self.config.color_end;
            let color = [
                c0[0] + (c1[0] - c0[0]) * t,
                c0[1] + (c1[1] - c0[1]) * t,
                c0[2] + (c1[2] - c0[2]) * t,
                c0[3] + (c1[3] - c0[3]) * t,
            ];
            out.push(SpriteFxCmd {
                center: p.pos,
                size: [s, s],
                pivot: [0.5, 0.5],
                rotation: p.rot,
                uv,
                color,
                texture: self.config.atlas.clone(),
                blend_mode: self.config.blend_mode,
                effect: SpriteEffect::None,
            });
        }
        Ok(out)
    }
}
