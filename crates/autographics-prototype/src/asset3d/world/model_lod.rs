//! Authored two-level mesh variants for imported characters. The primary
//! asset owns the pose, material bindings and sockets in both levels.
use super::*;
use crate::asset3d::lod::Selection;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Detail {
    source: String,
    base: Option<String>,
    distance: f32,
    #[serde(default = "default_hysteresis")]
    hysteresis: f32,
    #[serde(default)]
    center: [f32; 3],
}

fn default_hysteresis() -> f32 {
    0.08
}

impl Detail {
    fn validate(&self) -> Result<(), String> {
        if !is_model(&self.source)
            || !(0.0 < self.distance && self.distance <= 10_000.)
            || !(0.0..=0.25).contains(&self.hysteresis)
            || !self.center.iter().all(|x| x.abs() <= 100_000.)
        {
            return Err(
                "lod needs a model, distance in (0,10000], local center and hysteresis in 0..0.25"
                    .into(),
            );
        }
        Ok(())
    }
    fn select(&self, root: Mat4, eye: Vec3, last: Option<usize>) -> usize {
        let margin = match last {
            Some(0) => self.hysteresis,
            Some(_) => -self.hysteresis,
            None => 0.,
        };
        let center = root.transform_point3(self.center.into());
        usize::from(eye.distance(center) >= self.distance * (1. + margin))
    }
}

type CacheKey = (String, String, Option<String>);
pub(super) type Cache = BTreeMap<CacheKey, Arc<ImportedModel>>;

fn check_pair(high: &ImportedModel, low: &ImportedModel) -> Result<(), String> {
    let a = &high.geometry;
    let b = &low.geometry;
    let rest = DeformPhase {
        clip: None,
        seconds: 0.,
        looping: true,
    };
    if high.nodes.len() != low.nodes.len()
        || high
            .nodes
            .iter()
            .zip(&low.nodes)
            .any(|(a, b)| a.name != b.name || a.parent != b.parent || a.primitives != b.primitives)
        || a.nodes != b.nodes
        || a.skins != b.skins
        || high.sample_phase(rest)?.worlds != low.sample_phase(rest)?.worlds
        || high.morph_names != low.morph_names
        || a.meshes.len() != b.meshes.len()
        || a.meshes.iter().zip(&b.meshes).any(|(a, b)| {
            a.weights != b.weights
                || a.primitives.len() != b.primitives.len()
                || a.primitives.iter().zip(&b.primitives).any(|(a, b)| {
                    let layout = |p: &Option<Arc<crate::assets::glb::DeformPrimitive>>| {
                        p.as_ref()
                            .map(|g| (g.influences.is_some(), g.targets.len()))
                    };
                    layout(a) != layout(b)
                })
        })
    {
        return Err(
            "lod requires the same node layout, rest pose, skins and morph channels".into(),
        );
    }
    let hi = &high.model.meshes;
    let lo = &low.model.meshes;
    if hi.len() != lo.len()
        || high.maps != low.maps
        || high.surface != low.surface
        || high.skin_scatter != low.skin_scatter
        || high.eye_optics != low.eye_optics
        || high.dermis != low.dermis
        || high.cornea_v2 != low.cornea_v2
        || hi.iter().zip(lo).any(|(a, b)| {
            let (Some(x), Some(y)) = (&a.visual, &b.visual) else {
                return true;
            };
            a.material != b.material
                || x.sampling != y.sampling
                || x.mesh_index != y.mesh_index
                || x.primitive_index != y.primitive_index
                || x.alpha_mode != y.alpha_mode
                || x.double_sided != y.double_sided
                || x.normal_scale != y.normal_scale
                || x.emissive_factor != y.emissive_factor
        })
    {
        return Err("lod requires matching material slots, textures and surface flags".into());
    }
    let mut reduced = false;
    for (a, b) in hi.iter().zip(lo) {
        if b.positions.len() > a.positions.len() || b.indices.len() > a.indices.len() {
            return Err("lod cannot increase a primitive's geometry".into());
        }
        reduced |= b.indices.len() < a.indices.len();
    }
    if !reduced {
        return Err("lod must reduce triangle count".into());
    }
    Ok(())
}

pub(super) fn load(
    high: &Asset,
    spec: &Detail,
    root: &Path,
    files: &mut package::Bundle,
    cache: &mut Cache,
    stats: &mut WorldStats,
) -> Result<Arc<ImportedModel>, String> {
    let Asset::Model(full) = high else {
        return Err("asset.lod requires an imported model".into());
    };
    spec.validate()?;
    let key = (
        full.model.source_sha256.clone(),
        spec.source.clone(),
        spec.base.clone(),
    );
    if let Some(level) = cache.get(&key) {
        return Ok(level.clone());
    }
    if cache.len() >= 256 {
        return Err("imported LOD limit 256".into());
    }
    relative(root, &spec.source)?;
    if let Some(base) = &spec.base {
        relative(root, base)?;
    }
    let mut low = import::load_with_base(root, &spec.source, spec.base.as_deref())?;
    check_pair(full, &low)?;
    for dep in &low.dependencies {
        files.reference(dep)?;
    }
    // The high material is already charged and may be overridden per actor.
    low.maps.clone_from(&full.maps);
    for mesh in &low.model.meshes {
        stats.scene.lod_vertices += mesh.positions.len();
        stats.scene.lod_triangles += mesh.indices.len() / 3;
    }
    let level = Arc::new(low);
    cache.insert(key, level.clone());
    Ok(level)
}

type MeshKey = (String, String);
pub(super) struct Switch {
    meshes: [Vec<MeshKey>; 2],
    pub selected: Option<usize>,
}

impl Switch {
    pub fn upload(
        gpu: &GpuDevice,
        store: &mut MeshStore,
        parts: &[InstancedLitBatch],
        low: &ImportedModel,
    ) -> Result<Self, String> {
        let high = parts.iter().map(|p| p.mesh.clone()).collect::<Vec<_>>();
        let mut reduced = Vec::with_capacity(high.len());
        for n in &low.nodes {
            for &i in &n.primitives {
                let name = store
                    .get_or_upload_scene_with_uv(gpu, &low.model, i)
                    .map_err(|e| e.to_string())?
                    .0;
                reduced.push((low.model.source_sha256.clone(), name));
            }
        }
        if high.len() != reduced.len() {
            return Err("lod batch count mismatch".into());
        }
        Ok(Self {
            meshes: [high, reduced],
            selected: None,
        })
    }
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.meshes.iter().flatten().map(|k| k.0.as_str())
    }
    pub fn apply(
        &mut self,
        spec: &Detail,
        root: Mat4,
        eye: Vec3,
        batches: &mut [InstancedLitBatch],
    ) -> usize {
        let level = spec.select(root, eye, self.selected);
        if self.selected != Some(level) {
            for (dst, src) in batches.iter_mut().zip(&self.meshes[level]) {
                dst.mesh.clone_from(src);
            }
            self.selected = Some(level);
        }
        level
    }
    pub fn selections(
        &self,
        high: &ImportedModel,
        low: &ImportedModel,
        start: usize,
    ) -> Vec<Selection> {
        let level = self.selected.unwrap_or(0);
        let active = if level == 1 { low } else { high };
        high.nodes
            .iter()
            .flat_map(|n| &n.primitives)
            .enumerate()
            .map(|(batch, &idx)| {
                let mesh = &active.model.meshes[idx];
                Selection {
                    batch: start + batch,
                    level,
                    vertices: mesh.positions.len(),
                    triangles: mesh.indices.len() / 3,
                    full_triangles: high.model.meshes[idx].indices.len() / 3,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distance_uses_transformed_center_and_hysteresis() {
        let spec: Detail = serde_json::from_value(
            json!({"source":"far.af9","distance":4.,"center":[0.,1.,0.],"hysteresis":0.125}),
        )
        .unwrap();
        spec.validate().unwrap();
        let root = Mat4::from_translation(Vec3::new(-5., 2., 0.));
        let at = |z, last| spec.select(root, Vec3::new(-5., 3., z), last);
        assert_eq!(at(3.99, None), 0);
        assert_eq!(at(4., None), 1);
        assert_eq!(at(4.49, Some(0)), 0);
        assert_eq!(at(4.5, Some(0)), 1);
        assert_eq!(at(3.5, Some(1)), 1);
        assert_eq!(at(3.49, Some(1)), 0);
    }
    #[test]
    fn reject_bad_model_or_band() {
        for row in [
            json!({"source":"far.af9","distance":0.}),
            json!({"source":"far.unknown","distance":1.}),
            json!({"source":"far.af9","distance":1.,"hysteresis":0.29}),
        ] {
            let d: Detail = serde_json::from_value(row).unwrap();
            assert!(d.validate().is_err());
        }
    }
}
