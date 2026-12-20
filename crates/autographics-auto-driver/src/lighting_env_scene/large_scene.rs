//! Resident W3-1 large-scene state: frustum-culled LOD batches + BVH picking,
//! heightmap terrains, greedy-meshed voxel chunks, and 256-light clustered grid.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use ace_av::age_package::{
    project_large_scene, ExecLimits, InteractionEventSession, LargeSceneCommand,
    ObservedLargeScene, VoxelPreset as AvVoxelPreset,
};
use ace_core::source::age_package::AgePackageCompilation;
use ace_core::source::age_resources::CAP_AGE3D_LARGE_SCENE_PERF;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::clustered_lights::{
    ClusteredLightGrid, ClusteredLightsSpec, ClusteredLightsStats, MAX_CLUSTERED_POINT_LIGHTS,
};
use agp::render3d::culling::{BatchedLodSpec, BatchedLodState, BatchedLodStats};
use agp::render3d::lighting_env::PointLightDef;
use agp::render3d::raycast::ScreenRay;
use agp::render3d::terrain::{TerrainMesh, TerrainSpec, TerrainStats};
use agp::render3d::voxel::{VoxelChunk, VoxelChunkSpec, VoxelHit, VoxelMeshStats, VoxelPreset};
use glam::{Mat4, Vec3};
use serde::Serialize;

use super::{
    join, project_interaction, publish, AgeSession, InteractionProfile, LightingEnvSession,
    PickingEvent3d, PreparedLightingEnv, ProjectedLightingEnv,
};

type Dispatch<'a> = dyn FnOnce(&InteractionEventSession, &ExecLimits) -> Result<(), String> + 'a;

#[derive(Clone)]
struct BatchedEntry {
    state: BatchedLodState,
    selected: Option<u32>,
    stats: BatchedLodStats,
}

#[derive(Clone)]
pub(super) struct LargeSceneState {
    batched: BTreeMap<String, BatchedEntry>,
    terrains: BTreeMap<String, TerrainMesh>,
    voxels: BTreeMap<String, VoxelChunk>,
    clustered: BTreeMap<String, (ClusteredLightsSpec, ClusteredLightsStats)>,
    last_pick: Option<PickingEvent3d>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LargeSceneWitness {
    pub profile: &'static str,
    pub batched_meshes: BTreeMap<String, BatchedLodStats>,
    pub terrains: BTreeMap<String, TerrainStats>,
    pub voxel_chunks: BTreeMap<String, VoxelMeshStats>,
    pub clustered_lights: BTreeMap<String, ClusteredLightsStats>,
    pub last_pick: Option<PickingEvent3d>,
}

impl LargeSceneState {
    pub(super) fn from_compiled(
        compiled: &AgePackageCompilation,
        component: usize,
    ) -> Result<Self, String> {
        let observed = project_large_scene(&compiled.description, component)
            .unwrap_or_else(ObservedLargeScene::default);
        let mut batched = BTreeMap::new();
        for (name, cfg) in observed.batched_meshes {
            let state = BatchedLodState::build(
                name.clone(),
                BatchedLodSpec {
                    kind: cfg.kind,
                    count: cfg.count,
                    spread: cfg.spread,
                    scale: cfg.scale,
                    lod_distances: cfg.lod_distances,
                    frustum_culling: cfg.frustum_culling,
                    use_lod: cfg.use_lod,
                    use_bvh: cfg.use_bvh,
                    pickable: cfg.pickable,
                    seed: cfg.seed,
                    color: cfg.color,
                    metallic: cfg.metallic,
                    roughness: cfg.roughness,
                    position: cfg.position,
                },
            )
            .map_err(|e| e.to_string())?;
            let stats = BatchedLodStats {
                total_instances: state.spec.count as usize,
                visible_instances: 0,
                culled_instances: 0,
                lod0_count: 0,
                lod1_count: 0,
                lod2_count: 0,
                draw_calls: 0,
                bvh_nodes_visited: 0,
            };
            batched.insert(
                name,
                BatchedEntry {
                    state,
                    selected: None,
                    stats,
                },
            );
        }
        let mut terrains = BTreeMap::new();
        for (name, cfg) in observed.terrains {
            let mesh = TerrainMesh::build(
                name.clone(),
                TerrainSpec {
                    width: cfg.width,
                    depth: cfg.depth,
                    segments_x: cfg.segments_x,
                    segments_z: cfg.segments_z,
                    height_scale: cfg.height_scale,
                    noise_freq: cfg.noise_freq,
                    octaves: cfg.octaves,
                    seed: cfg.seed,
                    position: cfg.position,
                    color_low: cfg.color_low,
                    color_high: cfg.color_high,
                    roughness: cfg.roughness,
                    metallic: cfg.metallic,
                    pickable: cfg.pickable,
                },
            )
            .map_err(|e| e.to_string())?;
            terrains.insert(name, mesh);
        }
        let mut voxels = BTreeMap::new();
        for (name, cfg) in observed.voxel_chunks {
            let preset = match cfg.preset {
                AvVoxelPreset::Hills => VoxelPreset::Hills,
                AvVoxelPreset::Arch => VoxelPreset::Arch,
                AvVoxelPreset::Flat => VoxelPreset::Flat,
                AvVoxelPreset::Empty => VoxelPreset::Empty,
            };
            let chunk = VoxelChunk::build(
                name.clone(),
                VoxelChunkSpec {
                    dim_x: cfg.dim_x,
                    dim_y: cfg.dim_y,
                    dim_z: cfg.dim_z,
                    voxel_size: cfg.voxel_size,
                    position: cfg.position,
                    preset,
                    greedy: cfg.greedy,
                    ao_strength: cfg.ao_strength,
                    seed: cfg.seed,
                    pickable: cfg.pickable,
                },
            )
            .map_err(|e| e.to_string())?;
            voxels.insert(name, chunk);
        }
        let mut clustered = BTreeMap::new();
        for (name, cfg) in observed.clustered_lights {
            let spec = ClusteredLightsSpec {
                count: cfg.count,
                radius: cfg.radius,
                energy: cfg.energy,
                decay: cfg.decay,
                spread_x: cfg.spread_x,
                spread_y: cfg.spread_y,
                spread_z: cfg.spread_z,
                height_min: cfg.height_min,
                height_max: cfg.height_max,
                orbit_speed: cfg.orbit_speed,
                seed: cfg.seed,
            };
            let empty = ClusteredLightGrid::empty().stats;
            clustered.insert(name, (spec, empty));
        }
        Ok(Self {
            batched,
            terrains,
            voxels,
            clustered,
            last_pick: None,
        })
    }

    pub(super) fn synchronize(
        &mut self,
        projected: &mut ProjectedLightingEnv,
        elapsed: f32,
        pixels: [f32; 2],
    ) -> Result<(), String> {
        let mut batches = Vec::new();
        for entry in self.batched.values_mut() {
            for (key, model) in entry.state.model_uploads() {
                projected
                    .models
                    .entry(key)
                    .or_insert_with(|| (Arc::clone(model), 0, false));
            }
            let (eval_batches, mut stats) = entry
                .state
                .evaluate_batches(projected.camera.eye, projected.view_proj, entry.selected)
                .map_err(|e| e.to_string())?;
            stats.bvh_nodes_visited = entry.state.last_bvh_nodes_visited;
            entry.stats = stats;
            batches.extend(eval_batches);
        }
        for terrain in self.terrains.values() {
            projected
                .models
                .entry(terrain.mesh_key.clone())
                .or_insert_with(|| (Arc::clone(&terrain.model), 0, false));
            batches.push(terrain.batch().map_err(|e| e.to_string())?);
        }
        for voxel in self.voxels.values() {
            projected
                .models
                .entry(voxel.mesh_key.clone())
                .or_insert_with(|| (Arc::clone(&voxel.model), 0, false));
            batches.push(voxel.batch().map_err(|e| e.to_string())?);
        }

        let start = projected
            .large_scene_batch_start
            .unwrap_or(projected.frame.batches.len());
        projected
            .frame
            .replace_batch_suffix(start, batches)
            .map_err(|e| e.to_string())?;
        projected.large_scene_batch_start = Some(start);

        let mut all_lights: Vec<PointLightDef> = Vec::new();
        let w = pixels[0].round().max(1.0) as u32;
        let h = pixels[1].round().max(1.0) as u32;
        for (spec, stats) in self.clustered.values_mut() {
            let group = spec.generate_lights(elapsed).map_err(|e| e.to_string())?;
            let grid = ClusteredLightGrid::build(
                &group,
                projected.view_proj,
                projected.camera.eye,
                w,
                h,
                200.0,
            )
            .map_err(|e| e.to_string())?;
            *stats = grid.stats;
            all_lights.extend(group);
        }
        projected
            .frame
            .set_clustered_lights(all_lights, 200.0)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub(super) fn command(&mut self, command: &LargeSceneCommand) -> Result<(), String> {
        match command {
            LargeSceneCommand::SetVoxel { id, x, y, z, block } => {
                let chunk = self
                    .voxels
                    .get_mut(id)
                    .ok_or_else(|| format!("large_scene.voxel: unknown voxelChunk3d {id:?}"))?;
                chunk.set_voxel(*x, *y, *z, *block).map_err(|e| e.to_string())?;
            }
            LargeSceneCommand::ToggleCulling { id, enabled } => {
                let entry = self
                    .batched
                    .get_mut(id)
                    .ok_or_else(|| format!("large_scene.batch: unknown batchedMesh3d {id:?}"))?;
                entry.state.spec.frustum_culling = *enabled;
            }
            LargeSceneCommand::ToggleLod { id, enabled } => {
                let entry = self
                    .batched
                    .get_mut(id)
                    .ok_or_else(|| format!("large_scene.batch: unknown batchedMesh3d {id:?}"))?;
                entry.state.spec.use_lod = *enabled;
            }
            LargeSceneCommand::SetLightCount { id, count } => {
                if *count == 0 || *count as usize > MAX_CLUSTERED_POINT_LIGHTS {
                    return Err(format!(
                        "large_scene.clustered: light count {} must be in [1, {MAX_CLUSTERED_POINT_LIGHTS}]",
                        count
                    ));
                }
                let (spec, _) = self
                    .clustered
                    .get_mut(id)
                    .ok_or_else(|| format!("large_scene.clustered: unknown clusteredLights3d {id:?}"))?;
                spec.count = *count;
            }
        }
        Ok(())
    }

    pub(super) fn raycast(&self, ray: ScreenRay) -> Result<Option<PickingEvent3d>, String> {
        let mut best: Option<PickingEvent3d> = None;
        let mut consider = |candidate: PickingEvent3d| {
            let replace = best
                .as_ref()
                .is_none_or(|prev| candidate.distance < prev.distance);
            if replace {
                best = Some(candidate);
            }
        };
        for (name, entry) in &self.batched {
            if !entry.state.spec.pickable {
                continue;
            }
            let mut cloned = entry.state.clone();
            if let (Some(hit), _) = cloned.raycast(ray, name).map_err(|e| e.to_string())? {
                consider(PickingEvent3d {
                    hit: true,
                    node_id: name.clone(),
                    instance_id: hit.instance_id,
                    point: hit.point.to_array(),
                    normal: hit.normal.to_array(),
                    distance: hit.distance,
                });
            }
        }
        for (name, terrain) in &self.terrains {
            if !terrain.spec.pickable {
                continue;
            }
            if let Some(hit) = terrain.raycast(ray.origin(), ray.direction(), ray.near(), ray.far()) {
                consider(PickingEvent3d {
                    hit: true,
                    node_id: name.clone(),
                    instance_id: None,
                    point: hit.point,
                    normal: hit.normal,
                    distance: hit.distance,
                });
            }
        }
        for (name, voxel) in &self.voxels {
            if !voxel.spec.pickable {
                continue;
            }
            if let Some(hit) = voxel.raycast(ray.origin(), ray.direction(), ray.near(), ray.far()) {
                consider(PickingEvent3d {
                    hit: true,
                    node_id: name.clone(),
                    instance_id: None,
                    point: hit.point,
                    normal: hit.normal.map(|v| v as f32),
                    distance: hit.distance,
                });
            }
        }
        Ok(best)
    }

    pub(super) fn apply_pick(&mut self, ray: ScreenRay, event: &PickingEvent3d, update_selection: bool) -> Result<(), String> {
        // Record BVH traversal count onto the active batched entry for witness observability.
        if let Some(entry) = self.batched.get_mut(&event.node_id) {
            if entry.state.spec.pickable {
                let (_, visited) = entry.state.raycast(ray, &event.node_id).map_err(|e| e.to_string())?;
                entry.state.last_bvh_nodes_visited = visited;
                entry.stats.bvh_nodes_visited = visited;
            }
            if update_selection && event.hit {
                entry.selected = event.instance_id;
            }
        } else {
            for (name, entry) in &mut self.batched {
                if entry.state.spec.pickable {
                    let (_, visited) = entry.state.raycast(ray, name).map_err(|e| e.to_string())?;
                    entry.state.last_bvh_nodes_visited = visited;
                    entry.stats.bvh_nodes_visited = visited;
                }
            }
        }
        self.last_pick = Some(event.clone());
        Ok(())
    }

    pub(super) fn witness(&self) -> LargeSceneWitness {
        LargeSceneWitness {
            profile: CAP_AGE3D_LARGE_SCENE_PERF,
            batched_meshes: self
                .batched
                .iter()
                .map(|(k, v)| (k.clone(), v.stats.clone()))
                .collect(),
            terrains: self
                .terrains
                .iter()
                .map(|(k, v)| (k.clone(), v.stats.clone()))
                .collect(),
            voxel_chunks: self
                .voxels
                .iter()
                .map(|(k, v)| (k.clone(), v.stats.clone()))
                .collect(),
            clustered_lights: self
                .clustered
                .iter()
                .map(|(k, (_, s))| (k.clone(), s.clone()))
                .collect(),
            last_pick: self.last_pick.clone(),
        }
    }

    pub fn terrain_height_at(&self, x: f32, z: f32) -> Option<f32> {
        self.terrains
            .values()
            .next()
            .map(|t| t.sample_world_height(x, z))
    }

    fn find_voxel(&self, chunk_id: &str) -> Option<&VoxelChunk> {
        if chunk_id.is_empty() {
            self.voxels.values().next()
        } else {
            self.voxels.get(chunk_id)
        }
    }

    pub(super) fn raycast_voxel(
        &self,
        chunk_id: &str,
        origin: Vec3,
        dir: Vec3,
        near: f32,
        far: f32,
    ) -> Option<VoxelHit> {
        self.find_voxel(chunk_id)
            .and_then(|chunk| chunk.raycast(origin, dir, near, far))
    }

    pub(super) fn set_voxel(
        &mut self,
        chunk_id: &str,
        x: u32,
        y: u32,
        z: u32,
        block: u8,
    ) -> Result<bool, String> {
        let chunk = if chunk_id.is_empty() {
            self.voxels.values_mut().next()
        } else {
            self.voxels.get_mut(chunk_id)
        }
        .ok_or_else(|| format!("large_scene.voxel: unknown voxelChunk3d {chunk_id:?}"))?;
        chunk.set_voxel(x, y, z, block).map_err(|e| e.to_string())
    }

    pub(super) fn voxel_stats(&self, chunk_id: &str) -> Option<VoxelMeshStats> {
        self.find_voxel(chunk_id).map(|c| c.stats.clone())
    }

    pub(super) fn voxel_spec(&self, chunk_id: &str) -> Option<VoxelChunkSpec> {
        self.find_voxel(chunk_id).map(|c| c.spec.clone())
    }
}

impl LightingEnvSession {
    pub fn mount_large_scene(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        project_root: PathBuf,
        pixels: [f32; 2],
        default_eye: Vec3,
        default_vp: Mat4,
    ) -> Result<Self, String> {
        let session = AgeSession::open_large_scene_modules(modules, entry).map_err(join)?;
        let interaction =
            InteractionProfile::open(session.compiled(), modules, session.scene_capabilities())?;
        let mut current = project_interaction(
            &interaction,
            session.compiled(),
            None,
            Some(&project_root),
            pixels,
            default_eye,
            default_vp,
            None,
        )?;
        let mut large_scene = LargeSceneState::from_compiled(session.compiled(), interaction.component)?;
        large_scene.synchronize(&mut current, 0.0, pixels)?;
        let mut mounted = PreparedLightingEnv {
            session,
            #[cfg(windows)]
            ac: None,
            #[cfg(windows)]
            a2r: None,
            project_root: Some(project_root),
            current,
            interaction: Some(interaction),
            wave2_life_ticks: false,
            wave2_effects: None,
        }
        .mount(runtime, pixels, default_eye, default_vp)?;
        mounted.large_scene = Some(large_scene);
        Ok(mounted)
    }

    pub fn has_large_scene(&self) -> bool {
        self.large_scene.is_some()
    }

    pub fn large_scene_witness(&self) -> Result<LargeSceneWitness, String> {
        if let Some(w3) = &self.wave3 {
            return Ok(w3.large_scene.witness());
        }
        self.large_scene
            .as_ref()
            .ok_or_else(|| "large_scene: no active large-scene state".to_owned())
            .map(LargeSceneState::witness)
    }

    pub fn large_scene_command(
        &mut self,
        runtime: &mut SurfaceRuntime,
        command: &LargeSceneCommand,
    ) -> Result<(), String> {
        if self.wave3.is_some() {
            return self.step_wave3(
                runtime,
                0.0,
                CameraControlInput::default(),
                Some(super::Wave3Command::LargeScene(command)),
                &[],
                None,
            );
        }
        self.step_large_scene(runtime, 0.0, CameraControlInput::default(), Some(command), None)
    }

    pub(super) fn reset_large_scene(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        let compiled = self.session.compiled();
        let profile = InteractionProfile::open(
            compiled,
            self.session.scene_modules(),
            self.session.scene_capabilities(),
        )?;
        let mut candidate = project_interaction(
            &profile,
            compiled,
            None,
            self.project_root.as_deref(),
            self.pixels,
            self.default_eye,
            self.default_vp,
            Some(&self.current),
        )?;
        let mut large_scene = LargeSceneState::from_compiled(compiled, profile.component)?;
        large_scene.synchronize(&mut candidate, 0.0, self.pixels)?;
        let uploads = publish(
            runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, 0.0,
        )?;
        self.current = candidate;
        self.interaction = Some(profile);
        self.large_scene = Some(large_scene);
        self.generation = next;
        self.mesh_uploads += uploads;
        self.elapsed = 0.0;
        Ok(())
    }

    pub(super) fn step_large_scene(
        &mut self,
        runtime: &mut SurfaceRuntime,
        seconds: f32,
        input: CameraControlInput,
        command: Option<&LargeSceneCommand>,
        dispatch: Option<Box<Dispatch<'_>>>,
    ) -> Result<(), String> {
        let next = self.next_generation(runtime)?;
        let elapsed = self.elapsed + seconds;
        if !seconds.is_finite() || seconds < 0.0 || !elapsed.is_finite() {
            return Err("large_scene.step: elapsed must be finite and nonnegative".into());
        }
        let profile = self
            .interaction
            .as_ref()
            .ok_or("large_scene: missing interaction profile")?;
        let mut large_scene = self
            .large_scene
            .clone()
            .ok_or("large_scene: no active large-scene state")?;
        if let Some(command) = command {
            large_scene.command(command)?;
        }
        let limits = ExecLimits::default();
        let operation = || {
            let has_dispatch = dispatch.is_some();
            if let Some(events) = &profile.events {
                if let Some(dispatch) = dispatch {
                    dispatch(events, &limits)?;
                }
            }
            let mut candidate = if has_dispatch || self.current.time_varying {
                project_interaction(
                    profile,
                    self.session.compiled(),
                    (elapsed > 0.0).then_some(elapsed),
                    self.project_root.as_deref(),
                    self.pixels,
                    self.default_eye,
                    self.default_vp,
                    Some(&self.current),
                )?
            } else {
                self.current.clone()
            };
            candidate.advance_camera(&self.current, input, seconds)?;
            large_scene.synchronize(&mut candidate, elapsed, self.pixels)?;
            let uploads = publish(
                runtime, self.surface, &candidate, &mut self.entity_layer, &self.poses, elapsed,
            )?;
            Ok((candidate, uploads))
        };
        let (candidate, uploads) = match &profile.events {
            Some(events) => events.transaction(&limits, operation),
            None => operation(),
        }?;
        self.current = candidate;
        self.large_scene = Some(large_scene);
        self.elapsed = elapsed;
        self.generation = next;
        self.mesh_uploads += uploads;
        Ok(())
    }
}
