//! Deterministic emitter clock, particle sampling, and LightingEnv billboard batches.

use std::collections::VecDeque;

use glam::{DVec3, Mat4, Quat, Vec3, Vec4};

use super::lighting_env::{
    BlendMode, InstancedLitBatch, InstancedLitItem, LightingEnvError, MaterialMaps,
};

pub const MAX_EMITTER_PARTICLES: usize = 16_384;
pub const MAX_SURFACE_PARTICLES: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EmitShape {
    Point,
    Sphere { radius: f32 },
    Box { half_extents: Vec3 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticleBlend {
    Alpha,
    Additive,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EmitterSpec {
    pub position: Vec3,
    pub shape: EmitShape,
    pub rate: f32,
    pub burst_count: u32,
    pub max_particles: usize,
    pub lifetime: [f32; 2],
    pub velocity_min: Vec3,
    pub velocity_max: Vec3,
    pub spread_degrees: f32,
    pub gravity: Vec3,
    pub damping: f32,
    pub size: [f32; 2],
    pub color: [Vec4; 2],
    pub blend: ParticleBlend,
    pub playing: bool,
    pub seed: u64,
}

impl Default for EmitterSpec {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            shape: EmitShape::Point,
            rate: 0.0,
            burst_count: 0,
            max_particles: 1_024,
            lifetime: [1.0; 2],
            velocity_min: Vec3::ZERO,
            velocity_max: Vec3::ZERO,
            spread_degrees: 0.0,
            gravity: Vec3::ZERO,
            damping: 0.0,
            size: [0.12, 0.03],
            color: [Vec4::ONE, Vec4::new(1.0, 1.0, 1.0, 0.0)],
            blend: ParticleBlend::Alpha,
            playing: true,
            seed: 0,
        }
    }
}

impl EmitterSpec {
    pub fn validate(&self) -> Result<(), LightingEnvError> {
        let shape_valid = match self.shape {
            EmitShape::Point => true,
            EmitShape::Sphere { radius } => radius.is_finite() && radius > 0.0,
            EmitShape::Box { half_extents } => {
                half_extents.is_finite() && half_extents.min_element() > 0.0
            }
        };
        if !(1..=MAX_EMITTER_PARTICLES).contains(&self.max_particles)
            || self.burst_count as usize > self.max_particles
        {
            return Err(LightingEnvError::Budget(
                "particles.emitter: active capacity or burst exceeds the emitter budget",
            ));
        }
        if !shape_valid
            || !self.position.is_finite()
            || !self.gravity.is_finite()
            || !self.rate.is_finite()
            || self.rate < 0.0
            || !self.damping.is_finite()
            || self.damping < 0.0
            || !(0.0..=180.0).contains(&self.spread_degrees)
            || !self.velocity_min.is_finite()
            || !self.velocity_max.is_finite()
            || !self.velocity_min.cmple(self.velocity_max).all()
            || !self.lifetime.into_iter().all(|t| t.is_finite() && t > 0.0)
            || self.lifetime[0] > self.lifetime[1]
            || !self.size.into_iter().all(|s| s.is_finite() && s >= 0.0)
            || !self
                .color
                .into_iter()
                .all(|c| c.is_finite() && c.min_element() >= 0.0 && c.w <= 1.0)
        {
            return Err(LightingEnvError::Invalid(
                "particles.emitter: invalid motion, lifetime or appearance",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleSample {
    pub id: u64,
    pub position: Vec3,
    pub age: f32,
    pub size: f32,
    pub color: Vec4,
}

#[derive(Debug, Clone)]
struct Birth {
    id: u64,
    at: f64,
    position: DVec3,
    velocity: DVec3,
    lifetime: f64,
}

#[derive(Debug, Clone)]
pub struct ParticleEmitter {
    spec: EmitterSpec,
    births: VecDeque<Birth>,
    clock: f64,
    emission_fraction: f64,
    next_id: u64,
    playing: bool,
}

impl ParticleEmitter {
    pub fn new(spec: EmitterSpec) -> Result<Self, LightingEnvError> {
        spec.validate()?;
        let (burst_count, playing) = (spec.burst_count, spec.playing);
        let mut emitter = Self {
            spec,
            births: VecDeque::new(),
            clock: 0.0,
            emission_fraction: 0.0,
            next_id: 0,
            playing,
        };
        emitter.burst(burst_count)?;
        Ok(emitter)
    }

    pub fn spec(&self) -> &EmitterSpec {
        &self.spec
    }

    pub fn active_count(&self) -> usize {
        self.births.len()
    }

    pub fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
    }

    pub fn set_position(&mut self, position: Vec3) -> Result<(), LightingEnvError> {
        if !position.is_finite() {
            return Err(LightingEnvError::Invalid("particles.position: expected finite coordinates"));
        }
        self.spec.position = position;
        Ok(())
    }

    pub fn burst_at(&mut self, count: u32, position: Vec3) -> Result<(), LightingEnvError> {
        let previous = self.spec.position;
        self.set_position(position)?;
        let result = self.burst(count);
        self.spec.position = previous;
        result
    }

    pub fn burst(&mut self, count: u32) -> Result<(), LightingEnvError> {
        let count = u64::from(count);
        if count > self.spec.max_particles as u64 {
            return Err(LightingEnvError::Budget(
                "particles.burst: count exceeds emitter capacity",
            ));
        }
        let clock = self.clock;
        let plan = self.spawn_plan(count, clock, |_| clock)?;
        self.commit_spawn(plan);
        Ok(())
    }

    pub fn advance(&mut self, seconds: f32) -> Result<(), LightingEnvError> {
        if !seconds.is_finite() || seconds < 0.0 {
            return Err(LightingEnvError::Invalid(
                "particles.step: elapsed time must be finite and nonnegative",
            ));
        }
        let seconds = f64::from(seconds);
        let clock = self.clock + seconds;
        let rate = if self.playing {
            f64::from(self.spec.rate)
        } else {
            0.0
        };
        let emissions = self.emission_fraction + rate * seconds;
        if emissions >= u64::MAX as f64 || !clock.is_finite() {
            return Err(LightingEnvError::Budget(
                "particles.step: emission clock exceeds the counter range",
            ));
        }
        let count = emissions as u64;
        let last_fraction = emissions.fract();
        let plan = self.spawn_plan(count, clock, |offset| {
            let elapsed = (offset as f64 + 1.0 - self.emission_fraction) / rate;
            self.clock + elapsed.min(seconds)
        })?;
        self.commit_spawn(plan);
        self.clock = clock;
        self.emission_fraction = last_fraction;
        Ok(())
    }

    pub fn samples(&self) -> impl Iterator<Item = ParticleSample> + '_ {
        self.births.iter().map(|birth| {
            let age = (self.clock - birth.at).max(0.0);
            let progress = (age / birth.lifetime) as f32;
            let position = particle_position(birth, age, self.spec.gravity, self.spec.damping);
            ParticleSample {
                id: birth.id,
                position,
                age: age as f32,
                size: self.spec.size[0] * (1.0 - progress) + self.spec.size[1] * progress,
                color: self.spec.color[0].lerp(self.spec.color[1], progress),
            }
        })
    }

    pub fn render_batch(
        &self,
        mesh: (String, String),
        maps: MaterialMaps,
    ) -> Result<Option<InstancedLitBatch>, LightingEnvError> {
        let items = self
            .samples()
            .map(|particle| {
                let matrix = Mat4::from_scale_rotation_translation(
                    Vec3::splat(particle.size),
                    Quat::IDENTITY,
                    particle.position,
                );
                InstancedLitItem::admit(matrix, particle.color.to_array(), 0.0, 1.0, [0.0; 3])
            })
            .collect::<Result<Vec<_>, _>>()?;
        if items.is_empty() {
            return Ok(None);
        }
        let blend = match self.spec.blend {
            ParticleBlend::Alpha => BlendMode::Normal,
            ParticleBlend::Additive => BlendMode::Additive,
        };
        Ok(Some(
            InstancedLitBatch::admit(mesh, items)?
                .with_material(true, blend, maps)
                .with_billboards(),
        ))
    }

    fn spawn_plan(
        &self,
        count: u64,
        clock: f64,
        birth_time: impl Fn(u64) -> f64,
    ) -> Result<SpawnPlan, LightingEnvError> {
        let next_id = self
            .next_id
            .checked_add(count)
            .ok_or(LightingEnvError::Budget(
                "particles.step: emission counter exhausted",
            ))?;
        let first_live_id = next_id.saturating_sub(self.spec.max_particles as u64);
        let first_new_id = self.next_id.max(first_live_id);
        let expires = |birth: &Birth| clock - birth.at >= birth.lifetime;
        let validate = |birth: &Birth| {
            if !particle_position(
                birth,
                clock - birth.at,
                self.spec.gravity,
                self.spec.damping,
            )
            .is_finite()
            {
                return Err(LightingEnvError::Invalid(
                    "particles.step: position is outside the finite render range",
                ));
            }
            Ok(())
        };
        for birth in self
            .births
            .iter()
            .filter(|birth| birth.id >= first_live_id && !expires(birth))
        {
            validate(birth)?;
        }
        let mut new_births = Vec::new();
        for id in first_new_id..next_id {
            let birth = sample_birth(&self.spec, id, birth_time(id - self.next_id));
            if !expires(&birth) {
                validate(&birth)?;
                new_births.push(birth);
            }
        }
        Ok(SpawnPlan {
            new_births,
            first_live_id,
            next_id,
            clock,
        })
    }

    fn commit_spawn(&mut self, plan: SpawnPlan) {
        self.births.retain(|birth| {
            birth.id >= plan.first_live_id && plan.clock - birth.at < birth.lifetime
        });
        self.births.extend(plan.new_births);
        self.next_id = plan.next_id;
    }
}

struct SpawnPlan {
    new_births: Vec<Birth>,
    first_live_id: u64,
    next_id: u64,
    clock: f64,
}

fn particle_position(birth: &Birth, age: f64, gravity: Vec3, damping: f32) -> Vec3 {
    let age = age.max(0.0);
    let damping = f64::from(damping);
    let (velocity_time, gravity_time) = if damping * age < 1.0e-5 {
        (age, 0.5 * age * age)
    } else {
        let velocity_time = -(-damping * age).exp_m1() / damping;
        (velocity_time, (age - velocity_time) / damping)
    };
    (birth.position + birth.velocity * velocity_time + gravity.as_dvec3() * gravity_time).as_vec3()
}

fn sample_birth(spec: &EmitterSpec, id: u64, at: f64) -> Birth {
    let random = |lane| unit_random(spec.seed, id, lane);
    let axis = || DVec3::new(random(0), random(1), random(2));
    let offset = match spec.shape {
        EmitShape::Point => DVec3::ZERO,
        EmitShape::Sphere { radius } => {
            let y = 2.0 * random(0) - 1.0;
            let theta = random(1) * std::f64::consts::TAU;
            let radial = (1.0 - y * y).sqrt();
            DVec3::new(radial * theta.cos(), y, radial * theta.sin())
                * (f64::from(radius) * random(2).cbrt())
        }
        EmitShape::Box { half_extents } => (2.0 * axis() - DVec3::ONE) * half_extents.as_dvec3(),
    };
    let velocity_min = spec.velocity_min.as_dvec3();
    let velocity_max = spec.velocity_max.as_dvec3();
    let mut velocity =
        velocity_min + (velocity_max - velocity_min) * DVec3::new(random(3), random(4), random(5));
    if spec.spread_degrees > 0.0 && velocity != DVec3::ZERO {
        let unit = velocity.normalize();
        let perpendicular = unit.any_orthonormal_vector();
        let theta = std::f64::consts::TAU * random(6);
        let minimum = f64::from(spec.spread_degrees).to_radians().cos();
        let cosine = minimum + random(7) * (1.0 - minimum);
        let direction = unit * cosine
            + (perpendicular * theta.cos() + unit.cross(perpendicular) * theta.sin())
                * (1.0 - cosine * cosine).sqrt();
        velocity = direction * velocity.length();
    }
    let minimum = f64::from(spec.lifetime[0]);
    let lifetime = minimum + (f64::from(spec.lifetime[1]) - minimum) * random(8);
    Birth {
        id,
        at,
        position: spec.position.as_dvec3() + offset,
        velocity,
        lifetime,
    }
}

fn unit_random(seed: u64, sequence: u64, lane: u64) -> f64 {
    let mut value = seed.wrapping_add(sequence.wrapping_mul(0x9e3779b97f4a7c15))
        ^ lane.wrapping_mul(0xd1342543de82ef95);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((value ^ (value >> 31)) >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0)
}
