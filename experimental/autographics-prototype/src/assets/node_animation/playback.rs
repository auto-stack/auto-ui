use glam::{Mat4, Quat, Vec3};

use super::{invalid, Animation};

type Local = (Vec3, Quat, Vec3);

/// Controls admitted as a unit for one animated instance. A seek is applied
/// by the caller once per authored request, before the next world tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaybackControls {
    pub clip: usize,
    pub rate: f32,
    pub paused: bool,
    pub looping: bool,
    pub duration: f32,
}

#[derive(Clone, Copy, Debug)]
struct Cursor {
    clip: usize,
    time: f64,
}

impl Cursor {
    fn duration(self, animation: &Animation) -> Result<f64, String> {
        animation
            .clips
            .get(self.clip)
            .map(|clip| f64::from(clip.duration))
            .ok_or_else(|| invalid("clip ordinal"))
    }

    fn advance(&mut self, end: f64, delta: f64, looping: bool) {
        let time = self.time + delta;
        self.time = if end == 0.0 {
            0.0
        } else if looping {
            time % end
        } else {
            time.min(end)
        };
    }

    fn sample(self, animation: &Animation) -> Result<Vec<Local>, String> {
        // The clock already applied wrap/clamp in f64. Avoid rounding up to
        // the loop endpoint and wrapping a second time inside the sampler.
        animation.locals(Some(self.clip), self.time as f32, false)
    }
}

#[derive(Clone, Debug)]
enum FromPose {
    Clip(Cursor),
    Interrupted(Vec<Local>),
}

#[derive(Clone, Debug)]
struct Transition {
    from: FromPose,
    elapsed: f64,
    duration: f64,
}

/// One instance's simulation state. Sampling is read-only. Only the world
/// owner advances this clock; multiple views can read the same result.
#[derive(Clone, Debug)]
pub struct Playback {
    cursor: Cursor,
    controls: PlaybackControls,
    transition: Option<Transition>,
}

impl Playback {
    pub fn new(animation: &Animation, controls: PlaybackControls) -> Result<Self, String> {
        Self::validate(animation, controls, None)?;
        Ok(Self {
            cursor: Cursor {
                clip: controls.clip,
                time: 0.0,
            },
            controls,
            transition: None,
        })
    }

    pub fn set(
        &mut self,
        animation: &Animation,
        controls: PlaybackControls,
        seek: Option<f32>,
    ) -> Result<(), String> {
        Self::validate(animation, controls, seek)?;
        if controls.clip != self.cursor.clip {
            self.transition = if controls.duration == 0.0 {
                None
            } else {
                let from = if self.transition.is_some() {
                    FromPose::Interrupted(self.local_pose(animation)?)
                } else {
                    FromPose::Clip(self.cursor)
                };
                Some(Transition {
                    from,
                    elapsed: 0.0,
                    duration: f64::from(controls.duration),
                })
            };
            self.cursor = Cursor {
                clip: controls.clip,
                time: 0.0,
            };
        }
        self.controls = controls;
        if let Some(seconds) = seek {
            self.cursor.time = 0.0;
            let duration = self.cursor.duration(animation)?;
            self.cursor
                .advance(duration, f64::from(seconds), controls.looping);
        }
        Ok(())
    }

    pub fn advance(&mut self, animation: &Animation, seconds: f32) -> Result<(), String> {
        self.tick(animation, seconds, false)
    }

    /// Advance one explicit simulation step while retaining the pause state.
    pub fn step(&mut self, animation: &Animation, seconds: f32) -> Result<(), String> {
        self.tick(animation, seconds, true)
    }

    fn tick(&mut self, animation: &Animation, seconds: f32, step: bool) -> Result<(), String> {
        if !seconds.is_finite() || seconds < 0.0 {
            return Err(invalid("world tick"));
        }
        if (self.controls.paused && !step) || seconds == 0.0 {
            return Ok(());
        }
        let delta = f64::from(seconds) * f64::from(self.controls.rate);
        let duration = self.cursor.duration(animation)?;
        if let Some(transition) = &mut self.transition {
            if let FromPose::Clip(cursor) = &mut transition.from {
                cursor.advance(cursor.duration(animation)?, delta, self.controls.looping);
            }
            transition.elapsed += f64::from(seconds);
            if transition.elapsed >= transition.duration {
                self.transition = None;
            }
        }
        self.cursor.advance(duration, delta, self.controls.looping);
        Ok(())
    }

    pub fn sample(&self, animation: &Animation) -> Result<Vec<Mat4>, String> {
        animation.worlds(&self.local_pose(animation)?)
    }

    fn validate(
        animation: &Animation,
        controls: PlaybackControls,
        seek: Option<f32>,
    ) -> Result<(), String> {
        if animation.clips.get(controls.clip).is_none() {
            return Err(invalid("clip ordinal"));
        }
        if !(0.0..=4.0).contains(&controls.rate) {
            return Err(invalid("playback rate must be in [0, 4]"));
        }
        if !controls.duration.is_finite() || controls.duration < 0.0 {
            return Err(invalid("transition duration"));
        }
        if seek.is_some_and(|seconds| !seconds.is_finite() || seconds < 0.0) {
            return Err(invalid("seek time"));
        }
        Ok(())
    }

    fn local_pose(&self, animation: &Animation) -> Result<Vec<Local>, String> {
        let mut pose = self.cursor.sample(animation)?;
        if let Some(transition) = &self.transition {
            let from_pose;
            let from = match &transition.from {
                FromPose::Clip(cursor) => {
                    from_pose = cursor.sample(animation)?;
                    &from_pose
                }
                FromPose::Interrupted(pose) => pose,
            };
            if from.len() != pose.len() {
                return Err(invalid("transition pose length"));
            }
            let weight = (transition.elapsed / transition.duration) as f32;
            for (&(from_t, from_r, from_s), (t, r, s)) in from.iter().zip(&mut pose) {
                *t = from_t * (1.0 - weight) + *t * weight;
                *r = from_r.slerp(*r, weight).normalize();
                *s = from_s * (1.0 - weight) + *s * weight;
            }
        }
        Ok(pose)
    }
}
