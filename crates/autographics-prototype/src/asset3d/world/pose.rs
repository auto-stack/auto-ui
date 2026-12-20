use super::*;

/// A name-addressable hierarchy in asset coordinates. Imported node indices
/// need not be parent-first. Keep the original indices for skin palettes.
pub(super) struct Hierarchy {
    pub names: Vec<String>,
    pub clips: Vec<String>,
    pub primary: Option<usize>,
    parents: Vec<Option<usize>>,
    order: Vec<usize>,
    rest: Vec<Mat4>,
    pub default_clip: String,
}
fn phase(index: Option<usize>, seconds: f32) -> DeformPhase {
    DeformPhase {
        clip: index,
        seconds,
        looping: true,
    }
}
fn local(worlds: &[Mat4], parent: Option<usize>, i: usize) -> Mat4 {
    parent.map_or(worlds[i], |p| worlds[p].inverse() * worlds[i])
}
fn trs(m: Mat4) -> Result<(Vec3, Quat, Vec3), String> {
    if !m.is_finite() || m.determinant().abs() < 1e-15 {
        return Err("invalid or collapsed joint".into());
    }
    let (s, r, p) = m.to_scale_rotation_translation();
    Ok((s, r.normalize(), p))
}
impl Hierarchy {
    pub fn new(asset: &Asset, rig: Option<&str>) -> Result<Self, String> {
        let mut h = Self {
            names: vec![],
            clips: vec![],
            parents: vec![],
            order: vec![],
            rest: vec![],
            primary: None,
            default_clip: String::new(),
        };
        match asset {
            Asset::Recipe(s) => {
                let rigs = &s.0.layout.skeletons;
                let idx = if let Some(name) = rig {
                    Some(
                        rigs.iter()
                            .position(|r| r.rig == name)
                            .ok_or_else(|| format!("unknown rig {name}"))?,
                    )
                } else {
                    (!rigs.is_empty()).then_some(0)
                };
                if let Some(i) = idx {
                    let r = &s.rigs()[&rigs[i].rig];
                    h.primary = Some(i);
                    h.names = (0..r.bone_count())
                        .map(|i| r.bone_name(i).unwrap().to_owned())
                        .collect();
                    h.parents = (0..r.bone_count()).map(|i| r.parent_index(i)).collect();
                    h.clips = r.clip_names().map(String::from).collect();
                    h.rest = r.sample("", 0.)?;
                    h.default_clip = rigs[i].clip.clone();
                }
            }
            Asset::Model(m) => {
                if rig.is_some() {
                    return Err("rig selector requires a procedural template".into());
                }
                h.names = m.nodes.iter().map(|n| n.name.clone()).collect();
                h.parents = m.nodes.iter().map(|n| n.parent).collect();
                h.rest = m.animation.sample(phase(None, 0.), None, 0.)?.worlds;
                h.clips = m.clip_names().map(str::to_owned).collect();
                if m.motion.is_some() {
                    h.default_clip = h.clips[0].clone();
                }
            }
        }
        if h.parents.len() != h.rest.len() {
            return Err("rest/node count mismatch".into());
        }
        let mut ready = vec![false; h.parents.len()];
        while h.order.len() < ready.len() {
            let n = h.order.len();
            for (i, &parent) in h.parents.iter().enumerate() {
                if !ready[i] && parent.is_none_or(|k| ready.get(k) == Some(&true)) {
                    h.order.push(i);
                    ready[i] = true;
                }
            }
            if h.order.len() == n {
                return Err("invalid skeleton parent graph".into());
            }
        }
        Ok(h)
    }
    pub fn index(&self, bone: &str) -> Result<usize, String> {
        let mut it = self
            .names
            .iter()
            .enumerate()
            .filter(|(_, n)| n.as_str() == bone && !bone.is_empty());
        let i = it
            .next()
            .ok_or_else(|| format!("unknown joint '{bone}'"))?
            .0;
        if it.next().is_some() {
            return Err(format!("ambiguous joint '{bone}'"));
        }
        Ok(i)
    }
    pub fn check(&self, clip: &str) -> Result<(), String> {
        if clip.is_empty() || self.clips.iter().any(|c| c == clip) {
            Ok(())
        } else {
            Err(format!("unknown clip '{clip}'"))
        }
    }
    // Reconstruct locals from the unmodified snapshot. A parent override must
    // propagate to all descendants exactly once even for unordered glTF nodes.
    pub fn adjust(
        &self,
        pose: &mut DeformPose,
        offsets: &std::collections::BTreeMap<usize, Quat>,
    ) -> Result<(), String> {
        if offsets.is_empty() {
            return Ok(());
        }
        let original = pose.worlds.clone();
        let mut moved = vec![false; original.len()];
        for &i in &self.order {
            let parent = self.parents[i];
            let override_q = offsets.get(&i);
            if override_q.is_none() && !parent.is_some_and(|p| moved[p]) {
                continue;
            }
            let mut m = local(&original, parent, i);
            if let Some(&q) = override_q {
                let (s, r, t) = trs(m)?;
                m = Mat4::from_scale_rotation_translation(s, (r * q).normalize(), t);
            }
            pose.worlds[i] = parent.map_or(m, |p| pose.worlds[p] * m);
            moved[i] = true;
        }
        Ok(())
    }
    fn sample(
        &self,
        asset: &Asset,
        clip: &str,
        time: f32,
        ground: Option<[f32; 2]>,
    ) -> Result<DeformPose, String> {
        match asset {
            Asset::Recipe(scene) => {
                let worlds = if let Some(i) = self.primary {
                    let s = &scene.0.layout.skeletons[i];
                    let rig = &scene.rigs()[&s.rig];
                    if let Some(heights) = ground.filter(|_| rig.foot_cycle(clip).is_some()) {
                        rig.sample_on_ground(clip, time + s.phase, heights)?
                    } else {
                        rig.sample(clip, time + s.phase)?
                    }
                } else {
                    vec![]
                };
                Ok(DeformPose {
                    worlds,
                    morph_weights: vec![],
                })
            }
            Asset::Model(m) => {
                let index = self.clips.iter().position(|c| c == clip);
                m.sample_phase(phase(index, time))
            }
        }
    }
    /// Interpolate local TRS and morph weights. Interpolating world matrices
    /// directly would shorten limbs and shear attachments during a turn.
    fn mix(&self, a: &DeformPose, b: &mut DeformPose, t: f32) -> Result<(), String> {
        let mut dst = vec![Mat4::IDENTITY; self.parents.len()];
        for &i in &self.order {
            let parent = self.parents[i];
            let (s0, q0, p0) = trs(local(&a.worlds, parent, i))?;
            let (s1, q1, p1) = trs(local(&b.worlds, parent, i))?;
            let local = Mat4::from_scale_rotation_translation(
                s0.lerp(s1, t),
                q0.slerp(q1, t).normalize(),
                p0.lerp(p1, t),
            );
            dst[i] = parent.map_or(local, |p| dst[p] * local);
        }
        b.worlds = dst;
        for (from, to) in a.morph_weights.iter().zip(&mut b.morph_weights) {
            for (a, b) in from.iter().zip(to) {
                *b = *a + (*b - *a) * t;
            }
        }
        Ok(())
    }
}

pub(super) struct Player {
    pub clip: String,
    pub ground: Option<[f32; 2]>,
    start: f32,
    offset: f32,
    fade: f32,
    from: Option<DeformPose>,
}
impl Player {
    pub fn new(p: &Plan) -> Self {
        Self {
            clip: p
                .entity
                .clip
                .clone()
                .unwrap_or_else(|| p.hierarchy.default_clip.clone()),
            start: 0.,
            ground: None,
            offset: p.entity.phase,
            fade: 0.,
            from: None,
        }
    }
    pub fn sample(&self, p: &Plan, a: &Asset, now: f32) -> Result<(DeformPose, f32), String> {
        let elapsed = (now - self.start).max(0.);
        let t = elapsed * p.entity.speed + self.offset;
        let mut pose = p.hierarchy.sample(a, &self.clip, t, self.ground)?;
        if let Some(from) = self.from.as_ref().filter(|_| elapsed < self.fade) {
            p.hierarchy.mix(from, &mut pose, elapsed / self.fade)?;
        }
        Ok((pose, t))
    }
    pub fn play(
        &mut self,
        p: &Plan,
        a: &Asset,
        clip: &str,
        now: f32,
        fade: f32,
    ) -> Result<(), String> {
        p.hierarchy.check(clip)?;
        if !now.is_finite() || now < 0. || !fade.is_finite() || fade < 0. {
            return Err("invalid transition time".into());
        }
        // Snapshot the currently blended pose so interrupting a fade is continuous.
        let from = if fade > 0. {
            Some(self.sample(p, a, now)?.0)
        } else {
            None
        };
        *self = Self {
            clip: clip.into(),
            start: now,
            ground: self.ground,
            offset: 0.,
            fade,
            from,
        };
        Ok(())
    }
}

pub(super) struct Retarget {
    pub source: usize,
    weight: f32,
    links: Vec<Option<usize>>,
}
impl Retarget {
    pub fn new(
        t: &Transfer,
        source: usize,
        src: &Hierarchy,
        dst: &Hierarchy,
    ) -> Result<Self, String> {
        if t.bones.is_empty() || !(0.0..=1.0).contains(&t.weight) {
            return Err("retarget needs a joint map and weight in 0..1".into());
        }
        let mut links = vec![None; dst.names.len()];
        for (target, from) in &t.bones {
            links[dst.index(target)?] = Some(src.index(from)?);
        }
        Ok(Self {
            source,
            links,
            weight: t.weight,
        })
    }
    /// Transfer rest-relative rotations in common asset axes. Keep target
    /// translations, scales, unlinked local tracks and all facial morphs.
    pub fn apply(
        &self,
        src: &Hierarchy,
        pose: &[Mat4],
        dst: &Hierarchy,
        target: &mut DeformPose,
    ) -> Result<(), String> {
        let mut out = vec![Mat4::IDENTITY; target.worlds.len()];
        for &i in &dst.order {
            let parent = dst.parents[i];
            let base = parent.map_or(Mat4::IDENTITY, |j| out[j]);
            let mut m = local(&target.worlds, parent, i);
            if let Some(j) = self.links[i] {
                let delta = trs(pose[j])?.1 * trs(src.rest[j])?.1.inverse();
                let local = trs(base)?.1.inverse() * delta * trs(dst.rest[i])?.1;
                let (scale, r, p) = trs(m)?;
                m = Mat4::from_scale_rotation_translation(
                    scale,
                    r.slerp(local.normalize(), self.weight).normalize(),
                    p,
                );
            }
            out[i] = base * m;
        }
        target.worlds = out;
        Ok(())
    }
}
