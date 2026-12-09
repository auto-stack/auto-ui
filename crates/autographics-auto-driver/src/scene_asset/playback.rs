use std::sync::Arc;

use ace_av::age_package::ObservedTransformClip;
use agp::assets::node_animation::{Animation, Playback, PlaybackControls};
use glam::{Mat4, Vec3};

use super::SceneDraw;
use crate::authoring::scene_assets::SceneAsset;

#[derive(Clone)]
pub(super) struct ScenePlayback {
    asset: Arc<SceneAsset>,
    label: String,
    offset: Mat4,
    clock: Playback,
    seek_serial: Option<i32>,
    targets: Vec<(usize, usize)>,
}

impl ScenePlayback {
    pub(super) fn prepare(
        asset: &Arc<SceneAsset>,
        label: &str,
        offset: [f32; 3],
        source: &ObservedTransformClip,
        previous: Option<&Self>,
    ) -> Result<Self, String> {
        let animation = asset
            .animation
            .as_ref()
            .ok_or("invalid: missing node animation")?;
        let clip = animation
            .clips
            .iter()
            .position(|clip| clip.name == source.clip)
            .ok_or_else(|| format!("invalid: animation clip {:?} does not exist", source.clip))?;
        let controls = PlaybackControls {
            clip,
            rate: source.rate,
            paused: !source.playing,
            looping: source.looping,
            duration: source.fade,
        };
        let previous =
            previous.filter(|old| old.asset.identity == asset.identity && old.label == label);
        let mut clock = match previous {
            Some(old) => old.clock.clone(),
            None => Playback::new(animation, controls)?,
        };
        let seek = source
            .seek
            .map(|(serial, seconds)| {
                if seconds < 0.0 || !seconds.is_finite() {
                    return Err("invalid: node animation seek time");
                }
                Ok((Some(serial) != previous.and_then(|old| old.seek_serial)).then_some(seconds))
            })
            .transpose()?
            .flatten();
        clock.set(animation, controls, seek)?;
        Ok(Self {
            asset: Arc::clone(asset),
            label: label.into(),
            offset: Mat4::from_translation(Vec3::from(offset)),
            clock,
            seek_serial: source.seek.map(|(serial, _)| serial),
            targets: Vec::new(),
        })
    }

    pub(super) fn add_targets(&mut self, draws: &mut Vec<SceneDraw>) -> Result<(), String> {
        for (primitive, node) in self.asset.select_parts(&self.label)? {
            self.targets
                .push((draws.len(), self.asset.animation_node(node)));
            draws.push(SceneDraw {
                asset: Arc::clone(&self.asset),
                primitive,
                world: Mat4::IDENTITY,
            });
        }
        self.apply(draws)
    }

    pub(super) fn pose_bytes(&self) -> usize {
        // Two sampled TRS poses, an optional interrupted pose, and world matrices.
        self.animation().nodes.len()
            * (3 * std::mem::size_of::<(Vec3, glam::Quat, Vec3)>() + std::mem::size_of::<Mat4>())
    }

    pub(super) fn tick(
        &mut self,
        elapsed: f32,
        step: bool,
        draws: &mut [SceneDraw],
    ) -> Result<(), String> {
        let animation = self.asset.animation.as_ref().expect("admitted animation");
        if step {
            self.clock.step(animation, elapsed)?;
        } else {
            self.clock.advance(animation, elapsed)?;
        }
        self.apply(draws)
    }

    fn animation(&self) -> &Animation {
        self.asset.animation.as_ref().expect("admitted animation")
    }

    fn apply(&self, draws: &mut [SceneDraw]) -> Result<(), String> {
        let pose = self.clock.sample(self.animation())?;
        for &(draw, node) in &self.targets {
            let world = self.offset * pose[node];
            if !world.is_finite() {
                return Err("invalid: nonfinite animated scene instance matrix".into());
            }
            draws[draw].world = world;
        }
        Ok(())
    }
}
