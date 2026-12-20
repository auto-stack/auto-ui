use super::super::render::FrameSource;
use super::*;
use crate::assets::textured::AlphaModeDef;
use pose::Player;

struct Actor {
    range: Range<usize>,
    local: Mat4,
    root: Mat4,
    player: Player,
    pose: DeformPose,
    socket_root: Mat4,
    procedural: Option<SceneInstance>,
    detail: Option<model_lod::Switch>,
    stationary: bool,
    offsets: std::collections::BTreeMap<usize, Quat>,
}
/// Mutable game state. The caller owns the GPU store and can draw other
/// geometry alongside these batches. No filesystem access during playback.
pub struct WorldInstance {
    project: Arc<Project>,
    actors: Vec<Actor>,
    frame: LightingEnvFrame,
}
fn imported_batches(
    a: &ImportedModel,
    gpu: &GpuDevice,
    store: &mut MeshStore,
) -> Result<Vec<InstancedLitBatch>, String> {
    let mut batches = Vec::new();
    let model = &a.model;
    for node in &a.nodes {
        for &i in &node.primitives {
            let m = &model.meshes[i];
            let v = m.visual.as_ref().ok_or("missing primitive address")?;
            let key = store
                .get_or_upload_scene_with_uv(gpu, model, i)
                .map_err(|e| e.to_string())?
                .0;
            let item = InstancedLitItem::admit(
                Mat4::IDENTITY,
                m.material.base_color,
                m.material.metallic,
                m.material.roughness.max(0.04),
                v.emissive_factor,
            )
            .and_then(|i| i.with_normal_scale(v.normal_scale))
            .map_err(|e| e.to_string())?;
            let blend = v.alpha_mode == AlphaModeDef::Blend;
            batches.push(
                InstancedLitBatch::admit((model.source_sha256.clone(), key), vec![item])
                    .map_err(|e| e.to_string())?
                    .with_material(
                        blend,
                        if blend {
                            BlendMode::Normal
                        } else {
                            BlendMode::Opaque
                        },
                        a.maps[i].clone(),
                    )
                    .with_skin_scatter(a.skin_scatter[i])
                    .with_character_surface(a.surface[i].0, a.surface[i].1)
                    .with_skin_closeup(a.surface[i].2)
                    .with_eye_optics(a.eye_optics[i])
                    .with_dermis(a.dermis[i])
                    .with_cornea_v2(a.cornea_v2[i])
                    .with_double_sided(v.double_sided)
                    .with_alpha_mask(matches!(v.alpha_mode, AlphaModeDef::Mask(_))),
            );
        }
    }
    Ok(batches)
}

impl World {
    pub fn instantiate(
        &self,
        gpu: &GpuDevice,
        store: &mut MeshStore,
    ) -> Result<WorldInstance, String> {
        let project = &self.0;
        let mut cache = BakeCache::default();
        let mut frame = project
            .recipe
            .environment
            .frame(&self.shots()[0], self.size())?;
        let mut batches = Vec::new();
        let mut actors = Vec::new();
        for p in &project.entities {
            let a = &project.assets[p.asset];
            let player = Player::new(p);
            let (pose, _) = player.sample(p, a, 0.)?;
            let start = batches.len();
            let (proc, parts, stationary) = match a {
                Asset::Recipe(s) => {
                    let mut instance = s.instantiate_cached(gpu, store, &mut cache)?;
                    instance.reset_detail();
                    let parts = instance.frame().batches.clone();
                    (Some(instance), parts, s.stats().skeletons == 0)
                }
                Asset::Model(m) => (
                    None,
                    imported_batches(m, gpu, store)?,
                    m.clip_names().next().is_none() && p.transfer.is_none(),
                ),
            };
            let slots = a.slots();
            let detail = p.lod.as_ref()
                .map(|low| model_lod::Switch::upload(gpu, store, &parts, low))
                .transpose()?;
            if slots.len() != parts.len() || slots.is_empty() {
                return Err(format!("{}: material slot count mismatch", p.entity.id));
            }
            for (slot, mut part) in slots.into_iter().zip(parts) {
                if let Some(name) = p.entity.overrides.get(slot).or(p.entity.material.as_ref()) {
                    let replacement = &project.materials[name];
                    let mut maps = match &replacement.spec {
                        Some(s) => cache.get(gpu, s)?,
                        None => MaterialMaps::default(),
                    };
                    if p.entity.keep_color_maps {
                        maps.albedo = part.maps.albedo.take();
                        maps.emissive = part.maps.emissive.take();
                    } else {
                        part.transparent = false;
                        part.alpha_mask = false;
                        part.blending = BlendMode::Opaque;
                    }
                    part.maps = maps;
                    part = part
                        .with_skin_scatter(false)
                        .with_skin_closeup(false)
                        .with_character_surface(false, false);
                    for item in &mut part.items {
                        let old = *item;
                        *item = InstancedLitItem {
                            model: item.model,
                            ..replacement.item
                        };
                        if p.entity.keep_color_maps {
                            for (v, base) in item.color.iter_mut().zip(old.color) {
                                *v *= base;
                            }
                            item.emissive = old.emissive;
                            item.uv_scale = old.uv_scale;
                            item.triplanar_scale = old.triplanar_scale;
                        }
                    }
                    if replacement.wet {
                        part = part.with_wet_surface();
                    }
                }
                for item in &mut part.items {
                    for (x, t) in item.color.iter_mut().zip(p.entity.tint) {
                        *x *= t;
                    }
                }
                batches.push(part);
            }
            actors.push(Actor {
                range: start..batches.len(),
                local: p.local,
                root: Mat4::ZERO,
                player,
                pose,
                socket_root: Mat4::IDENTITY,
                procedural: proc,
                detail,
                stationary,
                offsets: p.offsets.clone(),
            });
        }
        frame
            .replace_batch_suffix(0, batches)
            .map_err(|e| e.to_string())?;
        let mut world = WorldInstance {
            project: project.clone(),
            actors,
            frame,
        };
        world.animate(0.)?;
        Ok(world)
    }
}
impl WorldInstance {
    pub fn set_speech_track(
        &mut self,
        id: &str,
        track: Option<Arc<crate::asset3d::human::action::Track>>,
    ) -> Result<(), String> {
        let i = self.index(id)?;
        self.actors[i]
            .procedural
            .as_mut()
            .ok_or("expected a procedural portrait")?
            .set_speech_track(track)
    }
    /// All retained model keys, including inactive procedural and imported LODs.
    pub fn resident_model_ids(&self) -> impl Iterator<Item = &str> {
        self.frame.batches.iter().map(|b| b.mesh.0.as_str()).chain(
            self.actors
                .iter()
                .filter_map(|a| a.procedural.as_ref())
                .flat_map(SceneInstance::resident_model_ids),
        ).chain(self.actors.iter().filter_map(|a| a.detail.as_ref()).flat_map(model_lod::Switch::ids))
    }
    pub fn set_expression(
        &mut self,
        id: &str,
        pose: Option<crate::asset3d::human::expression::ExpressionPose>,
    ) -> Result<(), String> {
        let i = *self.project.ids.get(id).ok_or("unknown entity")?;
        self.actors[i]
            .procedural
            .as_mut()
            .ok_or("expected procedural expression channels")?
            .set_expression(pose)
    }
    pub fn set_facial_pose(
        &mut self,
        id: &str,
        pose: Option<crate::asset3d::human::expression::FacialPose>,
    ) -> Result<(), String> {
        let i = self.index(id)?;
        self.actors[i]
            .procedural
            .as_mut()
            .ok_or("expected a procedural portrait")?
            .set_facial_pose(pose)
    }
    pub fn lod_selections(&self) -> Map<Vec<crate::asset3d::lod::Selection>> {
        self.project
            .entities
            .iter()
            .zip(&self.actors)
            .filter_map(|(p, a)| {
                if let (Some(s), Some(low), Asset::Model(high)) =
                    (&a.detail, &p.lod, &self.project.assets[p.asset])
                {
                    return Some((p.entity.id.clone(), s.selections(high, low, a.range.start)));
                }
                let mut rows = a.procedural.as_ref()?.lod_selections();
                for row in &mut rows {
                    row.batch += a.range.start;
                }
                (!rows.is_empty()).then(|| (p.entity.id.clone(), rows))
            })
            .collect()
    }
    pub fn set_camera_eye(&mut self, eye: [f32; 3]) -> Result<(), String> {
        if !Vec3::from(eye).is_finite() {
            return Err("invalid camera position".into());
        }
        self.frame.eye_pos = eye.into();
        Ok(())
    }
    /// Restore authored transforms, clip choices, playback offsets and sockets.
    pub fn reset(&mut self) -> Result<(), String> {
        for (actor, plan) in self.actors.iter_mut().zip(&self.project.entities) {
            actor.local = plan.local;
            actor.player = Player::new(plan);
            actor.offsets.clone_from(&plan.offsets);
            actor.root = Mat4::ZERO;
            if let Some(detail) = &mut actor.detail {
                detail.selected = None;
            }
            if let Some(proc) = &mut actor.procedural {
                proc.reset_detail();
            }
        }
        self.animate(0.)
    }
    pub fn frame(&self) -> &LightingEnvFrame {
        &self.frame
    }
    pub fn batches(&self) -> &[InstancedLitBatch] {
        &self.frame.batches
    }
    pub fn has_entity(&self, id: &str) -> bool {
        self.project.ids.contains_key(id)
    }
    pub fn initial_transform(&self, id: &str) -> Option<Mat4> {
        Some(self.project.entities[*self.project.ids.get(id)?].local)
    }
    pub fn batch_range(&self, id: &str) -> Option<Range<usize>> {
        Some(self.actors[*self.project.ids.get(id)?].range.clone())
    }
    fn index(&self, id: &str) -> Result<usize, String> {
        self.project
            .ids
            .get(id)
            .copied()
            .ok_or_else(|| format!("unknown entity '{id}'"))
    }
    pub fn set_transform(&mut self, id: &str, local: Mat4) -> Result<(), String> {
        if !local.is_finite()
            || !local.determinant().is_finite()
            || local.determinant().abs() < 1e-15
            || local.row(3) != glam::Vec4::W
        {
            return Err("invalid entity transform".into());
        }
        let i = self.index(id)?;
        self.actors[i].local = local;
        Ok(())
    }
    /// Resolved transform after animate(), including any parent socket.
    pub fn transform(&self, id: &str) -> Result<Mat4, String> {
        Ok(self.actors[self.index(id)?].root)
    }
    pub fn joint(&self, id: &str, bone: &str) -> Result<Mat4, String> {
        let i = self.index(id)?;
        let actor = &self.actors[i];
        let j = self.project.entities[i].hierarchy.index(bone)?;
        Ok(actor.socket_root * actor.pose.worlds[j])
    }
    /// Start a clip, or use the empty name for bind pose. Fade in seconds.
    pub fn play(&mut self, id: &str, clip: &str, now: f32, fade: f32) -> Result<(), String> {
        let i = self.index(id)?;
        let p = &self.project.entities[i];
        self.actors[i]
            .player
            .play(p, &self.project.assets[p.asset], clip, now, fade)
    }
    pub fn clip(&self, id: &str) -> Result<&str, String> {
        Ok(&self.actors[self.index(id)?].player.clip)
    }
    /// Local XYZ degree offset after pose transfer. None restores the value
    /// declared by this entity. Repeated sampling never accumulates the offset.
    pub fn set_joint_rotation(
        &mut self,
        id: &str,
        joint: &str,
        degrees: Option<[f32; 3]>,
    ) -> Result<(), String> {
        let i = self.index(id)?;
        let p = &self.project.entities[i];
        let j = p.hierarchy.index(joint)?;
        let q = degrees
            .map(joint_delta)
            .transpose()?
            .or_else(|| p.offsets.get(&j).copied());
        let actor = &mut self.actors[i];
        if let Some(q) = q {
            actor.offsets.insert(j, q);
        } else {
            actor.offsets.remove(&j);
        }
        if actor.stationary {
            actor.root = Mat4::ZERO;
        }
        Ok(())
    }
    /// Set local left and right ground heights for this actor's primary rig.
    /// Call before animate(). Non-IK clips ignore the override, reset clears it.
    pub fn set_foot_ground(&mut self, id: &str, heights: Option<[f32; 2]>) -> Result<(), String> {
        let i = self.index(id)?;
        if let Some(h) = heights {
            if h.iter().any(|v| !(-0.4..=0.4).contains(v)) {
                return Err("ground heights outside -0.4..0.4 m".into());
            }
            let p = &self.project.entities[i];
            let (Asset::Recipe(s), Some(primary)) =
                (&self.project.assets[p.asset], p.hierarchy.primary)
            else {
                return Err("foot ground requires a procedural primary rig".into());
            };
            let rig = &s.rigs()[&s.0.layout.skeletons[primary].rig];
            if !rig.clip_names().any(|name| rig.foot_cycle(name).is_some()) {
                return Err("primary rig has no foot_ik clip".into());
            }
        }
        self.actors[i].player.ground = heights;
        Ok(())
    }
    pub fn animate(&mut self, seconds: f32) -> Result<(), String> {
        if !seconds.is_finite() || seconds < 0. {
            return Err("invalid world time".into());
        }
        for (i, p) in self.project.entities.iter().enumerate() {
            let (before, tail) = self.actors.split_at_mut(i);
            let actor = &mut tail[0];
            let root = match p.parent {
                None => actor.local,
                Some((parent, bone)) => {
                    let a = &before[parent];
                    bone.map_or(a.root, |j| a.socket_root * a.pose.worlds[j]) * actor.local
                }
            };
            if actor.stationary && actor.root == root && actor.detail.is_none() {
                continue;
            }
            if !root.is_finite() {
                return Err(format!("{}: invalid parent transform", p.entity.id));
            }
            let src = &self.project.assets[p.asset];
            let (mut pose, time) = actor.player.sample(p, src, seconds)?;
            if let Some(t) = &p.transfer {
                t.apply(
                    &self.project.entities[t.source].hierarchy,
                    &before[t.source].pose.worlds,
                    &p.hierarchy,
                    &mut pose,
                )?;
            }
            p.hierarchy.adjust(&mut pose, &actor.offsets)?;
            let dst = &mut self.frame.batches[actor.range.clone()];
            actor.socket_root = root;
            match src {
                Asset::Recipe(scene) => {
                    let instance = actor.procedural.as_mut().unwrap();
                    let primary = p.hierarchy.primary.map(|j| (j, pose.worlds.as_slice()));
                    let poses = scene.0.poses_with(time, &Map::new(), primary)?;
                    if let Some(k) = p.hierarchy.primary {
                        actor.socket_root = root * scene.0.layout.skeletons[k].root.resolve(&poses);
                    }
                    instance.apply_pose(&poses, time, root, self.frame.eye_pos)?;
                    for (out, row) in dst.iter_mut().zip(&instance.frame.batches) {
                        if out.mesh != row.mesh {
                            out.mesh.clone_from(&row.mesh);
                        }
                        for (item, local) in out.items.iter_mut().zip(&row.items) {
                            item.model = root * local.model;
                        }
                        if let Some(d) = row.deformation() {
                            out.set_deformation(d.clone());
                        }
                    }
                }
                Asset::Model(primary) => {
                    let mut m = primary.as_ref();
                    if let (Some(detail), Some(spec), Some(low)) =
                        (&mut actor.detail, &p.entity.asset.lod, &p.lod)
                    {
                        if detail.apply(spec, root, self.frame.eye_pos, dst) == 1 {
                            m = low;
                        }
                    }
                    let mut k = 0;
                    for (node, n) in m.nodes.iter().enumerate() {
                        if n.primitives.is_empty() {
                            continue;
                        }
                        let palette = pose.joint_palette(&m.geometry, node)?;
                        for &j in &n.primitives {
                            let out = &mut dst[k];
                            k += 1;
                            out.items[0].model = root * pose.worlds[node];
                            let v = m.model.meshes[j].visual.as_ref().unwrap();
                            if let Some(geometry) =
                                &m.geometry.meshes[v.mesh_index].primitives[v.primitive_index]
                            {
                                let d = skinning::DeformDraw::admit(
                                    geometry.clone(),
                                    palette.clone(),
                                    pose.morph_weights[node].clone(),
                                )
                                .map_err(|e| e.to_string())?;
                                out.set_deformation(d);
                            }
                        }
                    }
                }
            }
            if dst
                .iter()
                .flat_map(|b| &b.items)
                .any(|i| !i.model.is_finite())
            {
                return Err(format!("{}: invalid pose", p.entity.id));
            }
            actor.root = root;
            actor.pose = pose;
        }
        Ok(())
    }
}
impl FrameSource for WorldInstance {
    fn frame(&self) -> &LightingEnvFrame {
        &self.frame
    }
    fn update(&mut self, shot: &Shot, size: [u32; 2], weather: f32) -> Result<Mat4, String> {
        let vp = shot.camera(size)?.view_proj();
        self.set_camera_eye(shot.eye)?;
        self.animate(shot.time)?;
        let e = &self.project.recipe.environment;
        self.frame
            .set_clouds(e.clouds, weather)
            .map_err(|e| e.to_string())?;
        self.frame
            .set_wet_plane(e.wet_y, e.wet_strength, weather)
            .map_err(|e| e.to_string())?;
        self.frame.camera_vp = Some(vp);
        Ok(vp)
    }
}
impl SceneRenderer<WorldInstance> {
    /// Other entities still write depth, so an occluded subject fails QA.
    pub fn render_entity_mask(
        &mut self,
        gpu: &GpuDevice,
        view: &wgpu::TextureView,
        size: [u32; 2],
        shot: &Shot,
        id: &str,
    ) -> Result<(), String> {
        let range = self
            .instance
            .batch_range(id)
            .ok_or_else(|| format!("unknown QA subject: {id}"))?;
        let vp = self.instance.update(shot, size, 0.)?;
        self.mask_pass(gpu, view, size, shot, vp, Some(range))
    }
}
