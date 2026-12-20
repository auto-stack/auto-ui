//! Parent-first hierarchies shared by rigid parts and smooth skin bindings.
//! Bind rotations are XYZ Euler angles in degrees.
//! Local rotation tracks compose in declaration order. Only roots translate, in
//! rig space, so every link keeps its bind length. Key pairs are [seconds, value].
//! Sampled matrices are absolute in rig space. SkinBinding applies the inverse rest pose.

use glam::{EulerRot, Mat4, Vec3};
use serde::{de, Deserialize, Serialize};
use std::{collections::BTreeMap, fmt, sync::OnceLock};

const MAX_BONES: usize = 128;
const MAX_CLIPS: usize = 64;
const MAX_TRACKS: usize = 512;
const MAX_KEYS: usize = 512;
const MAX_TOTAL_KEYS: usize = 16_384;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rig {
    bones: Vec<Bone>,
    #[serde(default, deserialize_with = "read_clips")]
    clips: BTreeMap<String, Clip>,
    // The document is private and immutable. Cache references and rest matrices
    // once, so sampling one clip never walks the key data of any other clip.
    #[serde(skip)]
    plan: OnceLock<Result<Plan, String>>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Bone {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent: Option<String>,
    #[serde(default)]
    offset: [f32; 3],
    #[serde(default)]
    rotation: [f32; 3],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Clip {
    duration: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    foot_ik: Option<super::human::FootIk>,
    #[serde(rename = "loop", default = "repeat")]
    looping: bool,
    tracks: Vec<Track>,
}

fn repeat() -> bool {
    true
}

// A plain BTreeMap would silently replace an earlier clip with the same name.
fn read_clips<'de, D: de::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Clip>, D::Error> {
    struct Clips;
    impl<'de> de::Visitor<'de> for Clips {
        type Value = BTreeMap<String, Clip>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a map of uniquely named animation clips")
        }
        fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut clips = BTreeMap::new();
            while let Some(name) = map.next_key::<String>()? {
                if clips.contains_key(&name) {
                    return Err(de::Error::custom(format!("duplicate clip '{name}'")));
                }
                clips.insert(name, map.next_value()?);
            }
            Ok(clips)
        }
    }
    d.deserialize_map(Clips)
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    #[default]
    Swing,
    Spin,
    Translate,
    Keyframes,
    TranslateKeys,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Track {
    bone: String,
    axis: [f32; 3],
    #[serde(default)]
    kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    amplitude: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cycles: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    phase: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    keys: Option<Vec<[f32; 2]>>,
}

#[derive(Clone, Debug)]
struct Plan {
    indices: BTreeMap<String, usize>,
    parents: Vec<Option<usize>>,
    rest: Vec<Mat4>,
    bindings: BTreeMap<String, Vec<(usize, Vec3)>>,
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && name.trim() == name && !name.contains(char::is_control)
}

// Keep local units and angles representable through the full transform chain.
fn valid_number(n: f32) -> bool {
    n.is_finite() && n.abs() <= 1_000_000.0
}

impl Rig {
    pub fn clip_names(&self) -> impl Iterator<Item = &str> {
        self.clips.keys().map(String::as_str)
    }
    pub fn bone_name(&self, index: usize) -> Option<&str> {
        self.bones.get(index).map(|b| b.name.as_str())
    }

    pub fn parent_index(&self, index: usize) -> Option<usize> {
        self.plan().ok()?.parents.get(index).copied().flatten()
    }

    pub fn bone_count(&self) -> usize {
        self.bones.len()
    }

    pub fn bone_index(&self, name: &str) -> Option<usize> {
        self.plan().ok()?.indices.get(name).copied()
    }

    pub fn validate(&self) -> Result<(), String> {
        self.plan().map(|_| ())
    }

    fn plan(&self) -> Result<&Plan, String> {
        self.plan
            .get_or_init(|| self.compile())
            .as_ref()
            .map_err(Clone::clone)
    }

    fn compile(&self) -> Result<Plan, String> {
        let n = self.bone_count();
        if !(1..=MAX_BONES).contains(&n) || self.clips.len() > MAX_CLIPS {
            return Err(format!(
                "rig needs 1..={MAX_BONES} bones and at most {MAX_CLIPS} clips"
            ));
        }
        let mut plan = Plan {
            indices: BTreeMap::new(),
            parents: Vec::with_capacity(n),
            rest: Vec::with_capacity(n),
            bindings: BTreeMap::new(),
        };
        for (index, b) in self.bones.iter().enumerate() {
            if !valid_name(&b.name) || plan.indices.contains_key(&b.name) {
                return Err(format!("invalid or duplicate bone '{}'", b.name));
            }
            let parent =
                match &b.parent {
                    None => None,
                    Some(name) => Some(*plan.indices.get(name).ok_or_else(|| {
                        format!("parent '{name}' must precede bone '{}'", b.name)
                    })?),
                };
            if !b.offset.into_iter().chain(b.rotation).all(valid_number) {
                return Err(format!("bone '{}' has invalid offset or rotation", b.name));
            }
            let [x, y, z] = b.rotation.map(f32::to_radians);
            plan.indices.insert(b.name.clone(), index);
            plan.parents.push(parent);
            plan.rest.push(
                Mat4::from_translation(Vec3::from_array(b.offset))
                    * Mat4::from_euler(EulerRot::XYZ, x, y, z),
            );
        }
        let mut remaining = MAX_TOTAL_KEYS;
        for (name, clip) in &self.clips {
            if !valid_name(name) || !clip.duration.is_finite() || clip.duration <= 0.0 {
                return Err(format!("invalid clip name or duration for '{name}'"));
            }
            if clip.tracks.len() > MAX_TRACKS {
                return Err(format!("clip '{name}' exceeds {MAX_TRACKS} tracks"));
            }
            let mut bindings = Vec::with_capacity(clip.tracks.len());
            if let Some(ik) = clip.foot_ik {
                super::human::validate_ik(ik, &plan.indices, &plan.parents)
                    .map_err(|e| format!("clip '{name}': {e}"))?;
            }
            for (i, track) in clip.tracks.iter().enumerate() {
                let &index = plan.indices.get(&track.bone).ok_or_else(|| {
                    format!(
                        "clip '{name}' track {i} references missing bone '{}'",
                        track.bone
                    )
                })?;
                let axis = track
                    .validate(clip.duration, plan.parents[index].is_none(), &mut remaining)
                    .map_err(|e| format!("clip '{name}' track {i} on '{}': {e}", track.bone))?;
                bindings.push((index, axis));
            }
            plan.bindings.insert(name.clone(), bindings);
        }
        Ok(plan)
    }

    pub fn check_clip(&self, clip: &str) -> Result<(), String> {
        self.validate()?;
        if !clip.is_empty() && !self.clips.contains_key(clip) {
            return Err(format!("unknown rig clip '{clip}'"));
        }
        Ok(())
    }

    /// Per-cycle support settings and cycle duration in seconds. An in-place
    /// gait expects the host to travel stride/duration metres per second.
    pub fn foot_cycle(&self, clip: &str) -> Option<(super::human::FootIk, f32)> {
        let clip = self.clips.get(clip)?;
        Some((clip.foot_ik?, clip.duration))
    }

    /// Empty clip selects the bind pose. Negative times wrap for looping clips
    /// and clamp to the initial frame for one-shot clips.
    pub fn sample(&self, clip: &str, seconds: f32) -> Result<Vec<Mat4>, String> {
        self.sample_ground(clip, seconds, None)
    }

    /// Supply the heights of the left and right support surfaces in rig metres.
    /// Heights can come from host ray casts. Only clips with foot_ik opt in.
    pub fn sample_on_ground(
        &self,
        clip: &str,
        seconds: f32,
        ground: [f32; 2],
    ) -> Result<Vec<Mat4>, String> {
        self.sample_ground(clip, seconds, Some(ground))
    }

    fn sample_ground(
        &self,
        clip: &str,
        seconds: f32,
        ground: Option<[f32; 2]>,
    ) -> Result<Vec<Mat4>, String> {
        if !seconds.is_finite() {
            return Err("sample time must be finite".into());
        }
        let plan = self.plan()?;
        let mut pose = plan.rest.clone();
        let mut solver = None;
        if !clip.is_empty() {
            let animation = self
                .clips
                .get(clip)
                .ok_or_else(|| format!("unknown rig clip '{clip}'"))?;
            let time = if animation.looping {
                seconds.rem_euclid(animation.duration)
            } else {
                seconds.clamp(0.0, animation.duration)
            };
            for (track, &(i, axis)) in animation.tracks.iter().zip(&plan.bindings[clip]) {
                let value = track.value(time, animation.duration);
                if track.translates() {
                    pose[i].w_axis += (axis * value).extend(0.0);
                } else {
                    pose[i] *= Mat4::from_axis_angle(axis, value.to_radians());
                }
            }
            solver = animation.foot_ik.map(|ik| (ik, time / animation.duration));
        }
        for (index, &parent) in plan.parents.iter().enumerate() {
            if let Some(p) = parent {
                pose[index] = pose[p] * pose[index];
            }
        }
        if let Some((mut ik, phase)) = solver {
            if let Some(heights) = ground {
                ik.ground = heights;
            }
            super::human::apply_pose(self, &mut pose, ik, phase)?;
        } else if ground.is_some() {
            return Err("sample_on_ground requires a clip with foot_ik".into());
        }
        Ok(pose)
    }
}

impl Track {
    fn translates(&self) -> bool {
        matches!(self.kind, Kind::Translate | Kind::TranslateKeys)
    }

    fn validate(
        &self,
        duration: f32,
        root: bool,
        remaining: &mut usize,
    ) -> Result<Vec3, &'static str> {
        let axis = Vec3::from_array(self.axis)
            .try_normalize()
            .ok_or("invalid axis")?;
        if self.translates() && !root {
            return Err("translation requires a root bone");
        }
        match self.kind {
            Kind::Keyframes | Kind::TranslateKeys => {
                if self.amplitude.is_some() || self.cycles.is_some() || self.phase.is_some() {
                    return Err("key tracks only accept keys, not oscillator parameters");
                }
                let keys = self.keys.as_ref().ok_or("missing keys")?;
                if !(2..=MAX_KEYS).contains(&keys.len()) || keys.len() > *remaining {
                    return Err("key budget is 2..=512 per track and 16384 per rig");
                }
                *remaining -= keys.len();
                let mut last = -1.0;
                for &[time, value] in keys {
                    if !(0.0..=duration).contains(&time) || time <= last || !valid_number(value) {
                        return Err("expected ordered [seconds, value] keys inside the clip");
                    }
                    last = time;
                }
            }
            Kind::Swing | Kind::Translate | Kind::Spin => {
                if self.keys.is_some() {
                    return Err("unexpected keys");
                }
                if !valid_number(self.phase.unwrap_or(0.0))
                    || !valid_number(self.cycles.unwrap_or(1.0))
                {
                    return Err("invalid phase or cycles");
                }
                if matches!(self.kind, Kind::Spin) {
                    if self.amplitude.is_some() {
                        return Err("spin uses cycles and phase only");
                    }
                } else if !self.amplitude.is_some_and(valid_number) {
                    return Err("missing or invalid amplitude");
                }
            }
        }
        Ok(axis)
    }

    fn value(&self, time: f32, duration: f32) -> f32 {
        if let Some(keys) = &self.keys {
            let i = keys.partition_point(|[t, _]| *t <= time);
            if i == 0 {
                return keys[0][1];
            }
            if i == keys.len() {
                return keys[i - 1][1];
            }
            let [ta, a] = keys[i - 1];
            let [tb, b] = keys[i];
            let u = (time - ta) / (tb - ta);
            return a + (b - a) * (u * u * (3.0 - 2.0 * u));
        }
        let angle =
            self.phase.unwrap_or(0.0) + (time / duration) * 360.0 * self.cycles.unwrap_or(1.0);
        match self.amplitude {
            Some(amplitude) => amplitude * angle.to_radians().sin(),
            None => angle,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn fixture(track: Value) -> Rig {
        serde_json::from_value(json!({
            "bones":[{"name":"base"},{"name":"pivot","parent":"base","offset":[0,1,0]},
                {"name":"tip","parent":"pivot","offset":[1,0,0]}],
            "clips":{"a":{"duration":2,"tracks":[track]}}
        }))
        .unwrap()
    }

    fn near(a: Vec3, b: Vec3) {
        assert!(a.distance(b) < 1e-5, "{a:?} vs {b:?}");
    }

    #[test]
    fn bind_pose_parent_rotation_and_wrap() {
        let rig = fixture(json!({"bone":"pivot","axis":[0,0,4],"amplitude":90}));
        rig.check_clip("").unwrap();
        assert_eq!(rig.bone_count(), 3);
        assert_eq!(rig.bone_index("tip"), Some(2));
        near(
            rig.sample("", 0.5).unwrap()[2].w_axis.truncate(),
            Vec3::X + Vec3::Y,
        );
        for t in [0.5, 2.5, -1.5] {
            let pose = rig.sample("a", t).unwrap();
            near(pose[2].w_axis.truncate(), Vec3::Y * 2.0);
            near(pose[1].w_axis.truncate(), Vec3::Y);
        }
        let copy: Rig = serde_json::from_str(&serde_json::to_string(&rig).unwrap()).unwrap();
        assert_eq!(rig.sample("a", 0.3), copy.sample("a", 0.3));
        assert!(rig.check_clip("unknown").is_err());
        assert!(rig.sample("", f32::NAN).is_err());
    }

    #[test]
    fn continuous_spin_and_root_motion() {
        let rig = fixture(json!({"kind":"spin","bone":"base","axis":[0,0,1],"cycles":-1}));
        near(rig.sample("a", 0.5).unwrap()[1].w_axis.truncate(), Vec3::X);
        let rig = fixture(json!({"kind":"translate","bone":"base","axis":[0,1,0],
            "amplitude":0.5,"phase":90}));
        near(
            rig.sample("a", 0.0).unwrap()[1].w_axis.truncate(),
            Vec3::Y * 1.5,
        );
    }

    #[test]
    fn one_shot_smooth_keys_and_endpoint_holds() {
        let rig: Rig = serde_json::from_value(json!({
            "bones":[{"name":"r","rotation":[0,0,90]}],
            "clips":{"a":{"duration":2,"loop":false,"tracks":[
                {"kind":"translate_keys","bone":"r","axis":[1,0,0],"keys":[[0,0],[1,1]]},
                {"kind":"keyframes","bone":"r","axis":[0,0,1],"keys":[[0,0],[2,90]]}
            ]}}
        }))
        .unwrap();
        near(
            rig.sample("a", -1.0).unwrap()[0].w_axis.truncate(),
            Vec3::ZERO,
        );
        near(
            rig.sample("a", 0.25).unwrap()[0].w_axis.truncate(),
            Vec3::X * 0.15625,
        );
        near(
            rig.sample("a", 3.0).unwrap()[0].transform_point3(Vec3::X),
            Vec3::ZERO,
        );
    }

    #[test]
    fn reject_ambiguous_or_unsafe_tracks_and_documents() {
        for track in [
            json!({"bone":"pivot","axis":[0,0,0],"amplitude":10}),
            json!({"bone":"unknown","axis":[1,0,0],"amplitude":10}),
            json!({"bone":"tip","axis":[1,0,0],"kind":"translate","amplitude":1}),
            json!({"bone":"base","axis":[1,0,0],"kind":"keyframes","keys":[[1,2],[1,3]]}),
            json!({"bone":"base","axis":[1,0,0],"kind":"spin","amplitude":4}),
        ] {
            assert!(fixture(track).sample("a", 0.0).is_err());
        }
        for bones in [
            json!([{"name":"r"},{"name":"r"}]),
            json!([{"name":"r","parent":"p"},{"name":"p"}]),
            json!(vec![json!({"name":"r"}); MAX_BONES + 1]),
        ] {
            let rig: Rig = serde_json::from_value(json!({"bones":bones})).unwrap();
            assert!(rig.validate().is_err());
        }
        assert!(serde_json::from_str::<Rig>(r#"{"bones":[{"name":"r","rotaiton":1}]}"#).is_err());
        assert!(serde_json::from_str::<Rig>(
            r#"{"bones":[{"name":"r"}],"clips":{
            "x":{"duration":1,"tracks":[]},"x":{"duration":2,"tracks":[]}}}"#
        )
        .is_err());
    }
}
