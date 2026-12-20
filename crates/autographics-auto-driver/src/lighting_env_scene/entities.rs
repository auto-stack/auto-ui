//! Optional AGE assets share the host's camera, lighting, depth target and mesh cache.
//! Keep projected batches intact so physics, picking and effects retain stable indices.
use super::{LightingEnvFrame, LightingEnvSession, ProjectedLightingEnv};
use agp::{
    asset3d::world::{World, WorldInstance},
    host::surface_runtime::SurfaceRuntime,
};
use glam::{Mat4, Quat, Vec3};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

type Poses = BTreeMap<String, (Vec3, Quat, Vec3)>;

#[derive(Default)]
pub(super) struct PoseState {
    pub(super) world: Poses,
    pub(super) view: Poses,
    pub(super) hide_view: bool,
}

pub(super) struct EntityLayer {
    instance: WorldInstance,
    count: usize,
    overrides: BTreeSet<String>,
    pub(super) presented: LightingEnvFrame,
}

impl EntityLayer {
    pub(super) fn reset(&mut self) -> Result<(), String> {
        self.instance.reset()?;
        self.overrides.clear();
        Ok(())
    }

    pub(super) fn keep_meshes<'a>(&'a self, active: &mut BTreeSet<&'a str>) {
        active.extend(self.instance.resident_model_ids());
    }

    pub(super) fn compose(
        &mut self,
        base: &ProjectedLightingEnv,
        poses: &PoseState,
        elapsed: f32,
    ) -> Result<LightingEnvFrame, String> {
        let mut replaced = BTreeSet::new();
        let mut roots = BTreeMap::new();
        for (id, row) in &base.physics_visuals {
            if !self.instance.has_entity(id) {
                continue;
            }
            if row.instanced {
                return Err(format!("asset3d: '{id}' must bind to a single visual"));
            }
            let root = row
                .mounted_pose(base)
                .ok_or_else(|| format!("asset3d: missing host pose for '{id}'"))?;
            replaced.extend(row.parts.iter().map(|(i, _)| *i));
            roots.insert(id, (root, false));
        }
        for (id, (range, root)) in &base.deform_visuals {
            if self.instance.has_entity(id) {
                replaced.extend(range.clone());
                roots.insert(id, (*root, false));
            }
        }
        for (index, local, id) in &base.view_space {
            if self.instance.has_entity(id) {
                replaced.insert(*index);
                roots.insert(id, (base.camera_to_world() * *local, true));
            }
        }
        for (map, view) in [(&poses.world, false), (&poses.view, true)] {
            for (id, &(pos, rot, scale)) in map {
                if self.instance.has_entity(id) {
                    let local = Mat4::from_scale_rotation_translation(scale, rot, pos);
                    let root = if view {
                        base.camera_to_world() * local
                    } else {
                        local
                    };
                    roots.insert(id, (root, view));
                }
            }
        }
        for id in &self.overrides {
            if !roots.contains_key(id) {
                if let Some(initial) = self.instance.initial_transform(id) {
                    self.instance.set_transform(id, initial)?;
                }
            }
        }
        let mut view_batches = BTreeSet::new();
        self.overrides.clear();
        for (id, (root, view)) in roots {
            // The authored transform remains a local alignment/scale offset.
            let initial = self
                .instance
                .initial_transform(id)
                .ok_or_else(|| format!("asset3d: unknown entity '{id}'"))?;
            self.instance.set_transform(id, root * initial)?;
            self.overrides.insert(id.clone());
            if view {
                view_batches.extend(
                    self.instance
                        .batch_range(id)
                        .ok_or_else(|| format!("asset3d: missing batch range for '{id}'"))?,
                );
            }
        }
        self.instance.set_camera_eye(base.frame.eye_pos.to_array())?;
        self.instance.animate(elapsed)?;
        let mut frame = base.frame.clone();
        let mut i = 0;
        frame.batches.retain(|_| {
            let keep = !replaced.contains(&i);
            i += 1;
            keep
        });
        let extra = self
            .instance
            .batches()
            .iter()
            .enumerate()
            .filter_map(|(index, batch)| {
                let view = view_batches.contains(&index);
                if view && poses.hide_view {
                    return None;
                }
                Some(batch.clone().with_view_space(view))
            })
            .collect();
        frame
            .replace_batch_suffix(frame.batches.len(), extra)
            .map_err(|e| e.to_string())?;
        Ok(frame)
    }
}

impl LightingEnvSession {
    /// Install once per mounted session. Failed loads leave the live store and frame unchanged.
    pub fn attach_entity_world(
        &mut self,
        runtime: &mut SurfaceRuntime,
        path: &Path,
    ) -> Result<(), String> {
        if self.entity_layer.is_some() {
            return Err("asset3d: session already has an entity world".into());
        }
        let next = self.next_generation(runtime)?;
        let world = World::load(path)?;
        let (layer, uploads) = runtime
            .with_scene3d_mut(self.surface, |scene, gpu| {
                let mut store = scene.store.staged();
                let before = store.uploaded_count();
                let instance = world.instantiate(gpu, &mut store)?;
                let mut layer = EntityLayer {
                    instance,
                    count: world.stats().entities,
                    overrides: BTreeSet::new(),
                    presented: self.current.frame.clone(),
                };
                layer.presented = layer.compose(&self.current, &self.poses, self.elapsed)?;
                scene
                    .mesh
                    .set_lighting_env_frame(gpu, Some(layer.presented.clone()))
                    .map_err(|e| e.to_string())?;
                let uploads = store.uploaded_count().saturating_sub(before);
                scene.store = store;
                Ok::<_, String>((layer, uploads))
            })
            .ok_or("asset3d: missing 3D surface")??;
        self.entity_layer = Some(layer);
        self.mesh_uploads += uploads as u64;
        self.generation = next;
        Ok(())
    }

    pub fn entity_count(&self) -> usize {
        self.entity_layer.as_ref().map_or(0, |layer| layer.count)
    }

    pub fn has_entity(&self, id: &str) -> bool {
        self.entity_layer
            .as_ref()
            .is_some_and(|layer| layer.instance.has_entity(id))
    }

    pub fn entity_transform(&self, id: &str) -> Option<Mat4> {
        self.entity_layer.as_ref()?.instance.transform(id).ok()
    }

    pub fn entity_joint(&self, id: &str, bone: &str) -> Option<Mat4> {
        self.entity_layer.as_ref()?.instance.joint(id, bone).ok()
    }

    /// Start a clip on this session's simulation clock. The next step publishes the pose.
    pub fn play_entity_clip(&mut self, entity: &str, clip: &str, fade: f32) -> Result<(), String> {
        let layer = self
            .entity_layer
            .as_mut()
            .ok_or("asset3d: no entity world mounted")?;
        layer.instance.play(entity, clip, self.elapsed, fade)
    }

    pub(super) fn request_entity_clip(
        &mut self,
        id: &str,
        clip: &str,
        fade: f32,
        restart: bool,
    ) -> bool {
        let Some(layer) = &self.entity_layer else {
            return false;
        };
        if !restart && layer.instance.clip(id).is_ok_and(|current| current == clip) {
            return true;
        }
        self.play_entity_clip(id, clip, fade).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agp::{
        render3d::{Camera3d, Projection},
        renderer::GpuDevice,
    };

    #[test]
    fn entity_world_shares_the_host_frame_and_retains_meshes() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/entity_world");
        let modules = vec![(
            "main".into(),
            include_str!("../../examples/entity_world/main.at").into(),
        )];
        let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
        let eye = Vec3::new(0.9, 1.8, 3.7);
        let vp = Camera3d {
            eye,
            target: Vec3::new(0., 0.64, 0.),
            up: Vec3::Y,
            projection: Projection::Perspective {
                fov_y_deg: 32.,
                aspect: 1.5,
                near: 0.1,
                far: 200.,
            },
        }
        .view_proj();
        let mut scene = LightingEnvSession::mount_materials_postfx(
            &mut runtime,
            &modules,
            "main",
            Some(root.clone()),
            [360., 240.],
            eye,
            vp,
        )
        .unwrap();
        let surface = scene.surface();
        let image = |rt: &mut SurfaceRuntime| {
            rt.frame(None, &Default::default()).unwrap();
            rt.capture(surface, "entity-world").unwrap().0
        };
        let original = image(&mut runtime);
        assert_eq!(scene.current_frame().total_instances, 2);
        assert!(scene
            .attach_entity_world(&mut runtime, &root.join("missing.json"))
            .is_err());
        assert_eq!(image(&mut runtime), original);

        let sidecar = root.join("entities.age3d.json");
        scene.attach_entity_world(&mut runtime, &sidecar).unwrap();
        assert!(scene.has_entity("west") && scene.has_entity("east"));
        assert!(!scene.has_entity("dock"));
        assert!(scene.attach_entity_world(&mut runtime, &sidecar).is_err());
        // Two seven-part vanes, a skinned GLB, a glTF with external image and
        // buffer, and the dock. There is no duplicate west proxy.
        assert_eq!(scene.current_frame().total_instances, 17);
        let start = image(&mut runtime);
        assert_ne!(start, original);
        let uploads = scene.mesh_uploads();
        let west = scene.entity_transform("west").unwrap();
        let east = scene.entity_transform("east").unwrap();
        assert_eq!(west.w_axis.x, -1.12);
        assert_eq!(east.w_axis.x, 1.22);
        let joint = scene.entity_joint("west", "turntable").unwrap();
        let prism = scene.entity_transform("prism").unwrap();
        scene.step(&mut runtime, 0.4).unwrap();
        assert_ne!(joint, scene.entity_joint("west", "turntable").unwrap());
        let hand = scene.entity_joint("keeper", "hand_r").unwrap();
        let moved = scene.entity_transform("prism").unwrap();
        assert_ne!(prism, moved);
        assert!(
            moved
                .w_axis
                .truncate()
                .distance(hand.transform_point3(Vec3::Z * 0.15))
                < 1e-5
        );
        assert!(scene.set_deform_actor_clip("keeper", Some("idle"), None, 0., true, false));
        assert_ne!(image(&mut runtime), start);
        assert!(scene.play_entity_clip("west", "invalid", 0.1).is_err());
        scene.play_entity_clip("west", "rock", 0.1).unwrap();
        scene.set_node_pose("west", Vec3::X, Quat::IDENTITY, Vec3::ONE);
        scene.set_node_pose("east", Vec3::Y, Quat::IDENTITY, Vec3::ONE);
        scene.step(&mut runtime, 0.2).unwrap();
        assert_eq!(scene.entity_transform("west").unwrap().w_axis.x, 1.0);
        assert_eq!(
            scene.entity_transform("east").unwrap(),
            Mat4::from_translation(Vec3::Y) * east
        );
        scene.clear_node_poses();
        scene.set_view_space_pose("east", -Vec3::Z, Quat::IDENTITY, Vec3::ONE);
        scene.set_hide_view_space(true);
        scene.step(&mut runtime, 0.1).unwrap();
        assert_eq!(scene.current_frame().total_instances, 10);
        scene.clear_view_space_poses();
        scene.set_hide_view_space(false);
        scene.resize(&mut runtime, [480., 320.]).unwrap();
        assert_eq!(scene.entity_transform("west").unwrap(), west);
        assert_eq!(scene.entity_transform("east").unwrap(), east);
        assert_eq!(scene.current_frame().total_instances, 17);
        scene.resize(&mut runtime, [360., 240.]).unwrap();
        scene.reset_elapsed(&mut runtime).unwrap();
        assert_eq!(image(&mut runtime), start);
        assert_eq!(scene.mesh_uploads(), uploads);
        scene.close(&mut runtime).unwrap();
        assert!(!scene.has_entity("east"));
        assert!(runtime.content(surface).is_none());
    }
}
