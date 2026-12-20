//! Bounded glTF deformation clips. Reuses the base checked TRS sampler.

use glam::Mat4;
use serde_json::Value;
use std::collections::BTreeSet;

use super::{
    access, array, index, interpolation, invalid, limit, Animation, Interpolation, MAX_CHANNELS,
    MAX_CLIPS, MAX_SAMPLES,
};
use crate::assets::glb::{DeformAsset, MAX_MORPH_TARGETS};

const MAX_DEFORM_NODES: usize = 512;

#[derive(Debug, Clone)]
struct MorphTrack {
    node: usize,
    count: usize,
    interpolation: Interpolation,
    times: Vec<f32>,
    values: Vec<[f32; MAX_MORPH_TARGETS]>,
}

#[derive(Debug, Clone)]
pub struct DeformClip {
    pub name: String,
    pub duration: f32,
    transform_clip: Option<usize>,
    morph_tracks: Vec<MorphTrack>,
}

#[derive(Debug, Clone)]
pub struct DeformAnimation {
    pub clips: Vec<DeformClip>,
    pub cpu_bytes: usize,
    transforms: Animation,
    weights: Vec<Vec<f32>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeformPhase {
    pub clip: Option<usize>,
    pub seconds: f32,
    pub looping: bool,
}

#[derive(Debug, Clone)]
pub struct DeformPose {
    pub worlds: Vec<Mat4>,
    pub morph_weights: Vec<Vec<f32>>,
}

impl DeformAnimation {
    pub fn from_parts(document: &Value, bin: &[u8], asset: &DeformAsset) -> Result<Self, String> {
        if !document.is_object() {
            return Err(invalid("deform document must be an object"));
        }
        let declared_nodes = array(document, "nodes")?;
        let declared_clips = array(document, "animations")?;
        if declared_nodes.len() > MAX_DEFORM_NODES || declared_clips.len() > MAX_CLIPS {
            return Err(limit("deform nodes512 or clips16"));
        }
        let mut transform_document = document.clone();
        if let Some(doc) = transform_document.as_object_mut() {
            doc.remove("skins");
        }
        for node in transform_document["nodes"]
            .as_array_mut()
            .into_iter()
            .flatten()
        {
            if let Some(node) = node.as_object_mut() {
                node.remove("skin");
                node.remove("weights");
            }
        }
        for mesh in transform_document["meshes"]
            .as_array_mut()
            .into_iter()
            .flatten()
        {
            if let Some(mesh) = mesh.as_object_mut() {
                mesh.remove("weights");
                if let Some(primitives) = mesh.get_mut("primitives").and_then(Value::as_array_mut) {
                    for primitive in primitives {
                        if let Some(primitive) = primitive.as_object_mut() {
                            primitive.remove("targets");
                        }
                    }
                }
            }
        }
        let weights = declared_nodes
            .iter()
            .zip(&asset.nodes)
            .map(|(node, deform)| {
                if let Some(weights) = &deform.weights {
                    return Ok(weights.clone());
                }
                let default = node
                    .get("mesh")
                    .map(index)
                    .transpose()?
                    .map(|mesh| {
                        asset
                            .meshes
                            .get(mesh)
                            .ok_or_else(|| invalid("deform mesh index"))
                    })
                    .transpose()?;
                Ok(default.map_or_else(Vec::new, |mesh| mesh.weights.clone()))
            })
            .collect::<Result<Vec<_>, String>>()?;
        if weights.len() != declared_nodes.len() {
            return Err(invalid("deform node count"));
        }

        let mut clips = Vec::new();
        let mut transform_clips = Vec::new();
        let mut names = BTreeSet::new();
        let mut channel_count = 0usize;
        let mut morph_samples = 0usize;
        for clip in declared_clips {
            let name = clip["name"]
                .as_str()
                .filter(|name| !name.is_empty() && name.len() <= 256)
                .ok_or_else(|| invalid("deform clip requires a name up to 256 bytes"))?;
            if !names.insert(name) {
                return Err(invalid("duplicate deform clip name"));
            }
            let channels = array(clip, "channels")?;
            let source_samplers = array(clip, "samplers")?;
            channel_count += channels.len();
            if channels.is_empty() || channel_count > MAX_CHANNELS {
                return Err(limit("deform channels128"));
            }
            let mut remapped = vec![None; source_samplers.len()];
            let mut trs_samplers = Vec::new();
            let mut trs_channels = Vec::new();
            let mut morph_tracks = Vec::new();
            let mut morph_nodes = BTreeSet::new();
            let mut duration: f32 = 0.0;
            for channel in channels {
                let sampler_index = index(&channel["sampler"])?;
                let sampler = source_samplers
                    .get(sampler_index)
                    .ok_or_else(|| invalid("sampler index"))?;
                if channel["target"]["path"] != "weights" {
                    let mapped = *remapped[sampler_index].get_or_insert_with(|| {
                        let slot = trs_samplers.len();
                        trs_samplers.push(sampler.clone());
                        slot
                    });
                    let mut channel = channel.clone();
                    channel["sampler"] = Value::from(mapped);
                    trs_channels.push(channel);
                    continue;
                }
                let node = index(&channel["target"]["node"])?;
                let count = weights
                    .get(node)
                    .map(Vec::len)
                    .filter(|n| (1..=MAX_MORPH_TARGETS).contains(n))
                    .ok_or_else(|| invalid("morph channel target must have 1–28 targets"))?;
                if !morph_nodes.insert(node) {
                    return Err(invalid("duplicate morph channel target"));
                }
                let interpolation = interpolation(sampler)?;
                let input = access(document, bin, &sampler["input"], "SCALAR", 1)?;
                let output = access(document, bin, &sampler["output"], "SCALAR", 1)?;
                if input.count.checked_mul(count) != Some(output.count) {
                    return Err(invalid("morph time/output arity"));
                }
                morph_samples = morph_samples
                    .checked_add(input.count)
                    .filter(|n| *n <= MAX_SAMPLES)
                    .ok_or_else(|| limit("morph samples8192"))?;
                let mut times = Vec::with_capacity(input.count);
                let mut values = Vec::with_capacity(input.count);
                let mut previous = -1.0;
                for i in 0..input.count {
                    let time = input.row(i)?.x;
                    if time <= previous || time < 0.0 {
                        return Err(invalid("strictly increasing nonnegative morph times"));
                    }
                    previous = time;
                    times.push(time);
                    let mut weights = [0.0; MAX_MORPH_TARGETS];
                    for (target, weight) in weights.iter_mut().enumerate().take(count) {
                        *weight = output.row(i * count + target)?.x;
                    }
                    values.push(weights);
                }
                duration = duration.max(previous);
                morph_tracks.push(MorphTrack {
                    node,
                    count,
                    interpolation,
                    times,
                    values,
                });
            }
            let transform_clip = if trs_channels.is_empty() {
                None
            } else {
                let index = transform_clips.len();
                transform_clips.push(serde_json::json!({ "name": name, "channels": trs_channels, "samplers": trs_samplers }));
                Some(index)
            };
            clips.push(DeformClip {
                name: name.to_owned(),
                duration,
                transform_clip,
                morph_tracks,
            });
        }
        transform_document["animations"] = Value::Array(transform_clips);
        let transforms = Animation::build(&transform_document, bin, true, MAX_DEFORM_NODES)?
            .0
            .ok_or_else(|| invalid("deform TRS payload"))?;
        for clip in &mut clips {
            if let Some(index) = clip.transform_clip {
                clip.duration = clip.duration.max(transforms.clips[index].duration);
            }
        }
        let samples = transforms
            .clips
            .iter()
            .flat_map(|clip| &clip.channels)
            .map(|channel| channel.times.len())
            .sum::<usize>();
        if morph_samples + samples > MAX_SAMPLES {
            return Err(limit("deform joint and morph samples8192"));
        }
        let cpu_bytes = transforms.cpu_bytes
            + morph_samples * (4 + MAX_MORPH_TARGETS * 4)
            + weights
                .iter()
                .map(|weights| weights.len() * 4)
                .sum::<usize>();
        Ok(Self {
            clips,
            cpu_bytes,
            transforms,
            weights,
        })
    }

    pub fn sample(
        &self,
        from: DeformPhase,
        to: Option<DeformPhase>,
        blend_weight: f32,
    ) -> Result<DeformPose, String> {
        if !(0.0..=1.0).contains(&blend_weight) {
            return Err(invalid("deform blend weight must be in [0, 1]"));
        }
        let mut locals = self.sample_locals(from)?;
        let mut weights = self.sample_weights(from)?;
        if let Some(to) = to {
            let to_locals = self.sample_locals(to)?;
            let to_weights = self.sample_weights(to)?;
            for (a, b) in locals.iter_mut().zip(to_locals) {
                a.0 = a.0 * (1.0 - blend_weight) + b.0 * blend_weight;
                a.1 = a.1.slerp(b.1, blend_weight).normalize();
                a.2 = a.2 * (1.0 - blend_weight) + b.2 * blend_weight;
            }
            for (a, b) in weights.iter_mut().zip(to_weights) {
                for (a, b) in a.iter_mut().zip(b) {
                    *a = *a * (1.0 - blend_weight) + b * blend_weight;
                }
            }
        }
        Ok(DeformPose {
            worlds: self.transforms.worlds(&locals)?,
            morph_weights: weights,
        })
    }

    fn clip_time(&self, phase: DeformPhase) -> Result<(Option<&DeformClip>, f32), String> {
        if !phase.seconds.is_finite() || phase.seconds < 0.0 {
            return Err(invalid("deform phase"));
        }
        let Some(index) = phase.clip else {
            return Ok((None, 0.0));
        };
        let clip = self
            .clips
            .get(index)
            .ok_or_else(|| invalid("deform clip ordinal"))?;
        let time = if phase.looping && clip.duration > 0.0 {
            phase.seconds % clip.duration
        } else {
            phase.seconds.min(clip.duration)
        };
        Ok((Some(clip), time))
    }

    fn sample_locals(
        &self,
        phase: DeformPhase,
    ) -> Result<Vec<(glam::Vec3, glam::Quat, glam::Vec3)>, String> {
        let (clip, time) = self.clip_time(phase)?;
        self.transforms
            .locals(clip.and_then(|clip| clip.transform_clip), time, false)
    }

    fn sample_weights(&self, phase: DeformPhase) -> Result<Vec<Vec<f32>>, String> {
        let mut weights = self.weights.clone();
        let (clip, time) = self.clip_time(phase)?;
        if let Some(clip) = clip {
            for track in &clip.morph_tracks {
                let next = track.times.partition_point(|value| *value <= time);
                let lo = next.saturating_sub(1);
                let hi = next.min(track.times.len() - 1);
                let factor = if lo == hi || track.interpolation == Interpolation::Step {
                    0.0
                } else {
                    (time - track.times[lo]) / (track.times[hi] - track.times[lo])
                };
                for (i, out) in weights[track.node].iter_mut().enumerate().take(track.count) {
                    *out = track.values[lo][i] * (1.0 - factor) + track.values[hi][i] * factor;
                }
            }
        }
        Ok(weights)
    }
}

impl DeformPose {
    pub fn joint_palette(&self, asset: &DeformAsset, node: usize) -> Result<Vec<Mat4>, String> {
        let definition = asset
            .nodes
            .get(node)
            .ok_or_else(|| invalid("deform palette node"))?;
        let Some(index) = definition.skin else {
            return Ok(Vec::new());
        };
        let skin = asset
            .skins
            .get(index)
            .ok_or_else(|| invalid("deform skin index"))?;
        let inverse_mesh = self
            .worlds
            .get(node)
            .ok_or_else(|| invalid("deform pose node"))?
            .inverse();
        skin.joints
            .iter()
            .zip(&skin.inverse_bind)
            .map(|(&joint, bind)| {
                let world = self
                    .worlds
                    .get(joint)
                    .ok_or_else(|| invalid("deform pose joint"))?;
                let result = inverse_mesh * *world * *bind;
                if !result.is_finite() {
                    return Err(invalid("finite joint palette matrix"));
                }
                Ok(result)
            })
            .collect()
    }
}
