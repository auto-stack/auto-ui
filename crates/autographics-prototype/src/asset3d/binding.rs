//! Deterministic rest-space envelope binding. This is a geometric initializer,
//! not a semantic classifier. Fit in Y-up, +Z-facing rest coordinates.
use super::{
    rig::Rig,
    templates::{self, BodyPlan},
};
use crate::assets::glb::{DeformPrimitive, VertexInfluence};
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// A contiguous group of vertices belonging to complete triangles. One bone
/// pins the part rigidly. Several bones restrict the smooth envelope search.
/// Independent UV islands of one accessory can belong to the same region.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub name: String,
    pub first: usize,
    pub count: usize,
    pub bones: Vec<String>,
}

/// Mesh-local hints for static GLB round trips and the recipe compiler.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BindingHints {
    pub plan: BodyPlan,
    #[serde(default)]
    pub regions: Vec<Region>,
    #[serde(default)]
    pub landmarks: BTreeMap<String, [f32; 3]>,
}

impl BindingHints {
    pub fn fit(
        &self,
        positions: &[[f32; 3]],
        edits: &BTreeMap<String, [f32; 3]>,
    ) -> Result<Rig, String> {
        let mut points = self.landmarks.clone();
        points.extend(edits.iter().map(|(k, v)| (k.clone(), *v)));
        templates::generate(self.plan, bounds(positions)?, &points)
    }
}

pub(super) struct Regions {
    pub(super) owner: Vec<usize>,
    pub(super) bones: Vec<Vec<usize>>,
}

impl Regions {
    pub(super) fn check(
        rig: &Rig,
        regions: &[Region],
        count: usize,
        indices: &[u32],
    ) -> Result<Self, String> {
        if regions.len() > 4096 {
            return Err("at most 4096 skin regions".into());
        }
        // Region zero has no restrictions. Adjacent ranges must not share triangles.
        let mut owner = vec![0; count];
        let mut bones = vec![Vec::new()];
        let mut names = BTreeSet::new();
        for part in regions {
            if !super::recipe::valid_id(&part.name)
                || !names.insert(&part.name)
                || !(1..=16).contains(&part.bones.len())
                || part.count == 0
                || part
                    .first
                    .checked_add(part.count)
                    .is_none_or(|end| end > count)
            {
                return Err(format!(
                    "invalid skin region '{}', check name, range and bones",
                    part.name
                ));
            }
            let mut joints = Vec::new();
            for bone in &part.bones {
                let joint = rig
                    .bone_index(bone)
                    .ok_or_else(|| format!("region '{}': unknown bone '{bone}'", part.name))?;
                if joints.contains(&joint) {
                    return Err(format!("region '{}': repeated bone '{bone}'", part.name));
                }
                joints.push(joint);
            }
            for tag in &mut owner[part.first..part.first + part.count] {
                if *tag != 0 {
                    return Err(format!("overlapping skin region '{}'", part.name));
                }
                *tag = bones.len();
            }
            bones.push(joints);
        }
        for face in indices.chunks_exact(3) {
            if face
                .iter()
                .any(|&i| owner[i as usize] != owner[face[0] as usize])
            {
                return Err("skin region splits a triangle; use separate vertex islands".into());
            }
        }
        Ok(Self { owner, bones })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum SkinMode {
    /// Smooth on organic rigs, component binding on a four-wheel rig.
    Auto,
    Smooth,
    Geodesic,
    VoxelGeodesic,
    /// One bone per connected component.
    Rigid,
}

#[derive(Clone)]
pub struct SkinBinding {
    pub geometry: Arc<DeformPrimitive>,
    pub inverse_bind: Vec<Mat4>,
    pub mixed_vertices: usize,
}

pub fn bounds(positions: &[[f32; 3]]) -> Result<[[f32; 3]; 2], String> {
    if positions.is_empty() || positions.len() > 1_000_000 {
        return Err("expected 1..1000000 vertices".into());
    }
    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = -low;
    for &p in positions {
        let v = Vec3::from_array(p);
        if !v.is_finite() {
            return Err("non-finite rest positions".into());
        }
        low = low.min(v);
        high = high.max(v);
    }
    Ok([low.to_array(), high.to_array()])
}

/// Fit a standard rest skeleton to raw model data and compute up to four
/// normalized influences per vertex. Landmarks are optional global positions.
pub fn auto_bind(
    plan: BodyPlan,
    positions: &[[f32; 3]],
    indices: &[u32],
    landmarks: &BTreeMap<String, [f32; 3]>,
) -> Result<(Rig, SkinBinding), String> {
    let rig = templates::generate(plan, bounds(positions)?, landmarks)?;
    let skin = SkinBinding::bind(&rig, positions, indices, SkinMode::Auto)?;
    Ok((rig, skin))
}

impl SkinBinding {
    pub fn bind(
        rig: &Rig,
        positions: &[[f32; 3]],
        indices: &[u32],
        mode: SkinMode,
    ) -> Result<Self, String> {
        Self::bind_regions(rig, positions, indices, mode, &[])
    }

    pub fn bind_regions(
        rig: &Rig,
        positions: &[[f32; 3]],
        indices: &[u32],
        mode: SkinMode,
        regions: &[Region],
    ) -> Result<Self, String> {
        use super::geodesic::{self, Method};
        match mode {
            SkinMode::Geodesic => {
                return geodesic::bind(rig, positions, indices, regions, Method::Surface)
            }
            SkinMode::VoxelGeodesic => {
                return geodesic::bind(rig, positions, indices, regions, Method::Voxel)
            }
            _ => {}
        }
        bounds(positions)?;
        if indices.is_empty()
            || indices.len() % 3 != 0
            || indices.len() > 3_000_000
            || indices.iter().any(|&i| i as usize >= positions.len())
        {
            return Err("skin needs valid triangle indices, maximum 3M indices".into());
        }
        let rest = rig.sample("", 0.)?;
        let origins: Vec<_> = rest.iter().map(|m| m.w_axis.truncate()).collect();
        let mut segments = Vec::new();
        // The trunk of a standing quadruped is much wider than its legs.
        // Scale the spine envelope by the measured shoulder span. A plain
        // centreline distance lets the front legs grab the sides of the ribs.
        let torso = match (
            rig.bone_index("spine"),
            rig.bone_index("chest"),
            rig.bone_index("front_left_upper"),
            rig.bone_index("front_right_upper"),
        ) {
            (Some(a), Some(b), Some(l), Some(r)) if mode == SkinMode::Auto => {
                let width = (origins[l].x - origins[r].x).abs();
                Some((a, b, width))
            }
            _ => None,
        };
        for (j, &end) in origins.iter().enumerate() {
            if let Some(p) = rig.parent_index(j) {
                let a = origins[p];
                let v = end - a;
                if v.length_squared() > 1e-12 {
                    let width = torso
                        .filter(|&(from, to, _)| from == p && to == j)
                        .map_or(0., |(_, _, width)| width);
                    segments.push((p, a, v, 1. / v.length_squared(), width));
                }
            }
        }
        let vehicle = mode == SkinMode::Auto
            && rig.bone_index("body").is_some()
            && WHEELS.iter().all(|n| rig.bone_index(n).is_some());
        if !regions.is_empty() && (vehicle || mode != SkinMode::Auto) {
            return Err("skin regions require non-vehicle auto binding".into());
        }
        let influences = if vehicle || mode == SkinMode::Rigid {
            components(positions, indices, rig, &origins, vehicle)?
        } else {
            if segments.is_empty() {
                return Err("smooth skin needs a non-zero bone segment".into());
            }
            let span = origins
                .iter()
                .fold((origins[0], origins[0]), |(a, b), &v| (a.min(v), b.max(v)));
            let radius = (span.1 - span.0).max_element() * 0.038;
            let mut distance = vec![f32::INFINITY; rest.len()];
            let mut weights = Vec::with_capacity(positions.len());
            let groups = (!regions.is_empty())
                .then(|| Regions::check(rig, regions, positions.len(), indices))
                .transpose()?;
            for (vertex, &point) in positions.iter().enumerate() {
                let allowed = groups
                    .as_ref()
                    .map_or(&[][..], |g| g.bones[g.owner[vertex]].as_slice());
                if let &[bone] = allowed {
                    weights.push(VertexInfluence {
                        joints: [bone as u16, 0, 0, 0],
                        weights: [1., 0., 0., 0.],
                    });
                    continue;
                }
                let p = Vec3::from_array(point);
                distance.fill(f32::INFINITY);
                let mut closest = 0;
                for &(j, a, dir, inv, width) in &segments {
                    if !allowed.is_empty() && !allowed.contains(&j) {
                        continue;
                    }
                    let u = ((p - a).dot(dir) * inv).clamp(0., 1.);
                    let mut delta = p - a - u * dir;
                    if width > 0. {
                        // Taper at the shoulder so the leg keeps full motion.
                        let half_width = width * (0.55 - 0.23 * u * u);
                        delta.x -= delta.x.clamp(-half_width, half_width);
                        let half_height = width * (0.30 - 0.16 * u * u);
                        delta.y -= delta.y.clamp(-half_height, half_height);
                    }
                    let d = delta.length_squared();
                    if d < distance[j] {
                        distance[j] = d;
                    }
                    if distance[j] < distance[closest] {
                        closest = j;
                    }
                }
                if !distance[closest].is_finite() {
                    return Err(format!("no weighting segment for skin vertex {vertex}"));
                }
                // Restrict smooth blends to adjacent links. A nearby tail or
                // the other leg should not pull a vertex across empty space.
                let mut best = Influences::default();
                let r2 = radius * radius;
                for (j, &d) in distance.iter().enumerate() {
                    if d > distance[closest] + 10. * r2 {
                        continue;
                    }
                    if j != closest
                        && rig.parent_index(j) != Some(closest)
                        && rig.parent_index(closest) != Some(j)
                    {
                        continue;
                    }
                    let ratio = (distance[closest] + r2) / (d + r2);
                    best.add(j, ratio * ratio * ratio);
                }
                weights.push(best.normalized()?);
            }
            weights
        };
        Self::from_weights(rest, influences)
    }
    pub(super) fn from_weights(
        rest: Vec<Mat4>,
        influences: Vec<VertexInfluence>,
    ) -> Result<Self, String> {
        let mixed_vertices = influences.iter().filter(|v| v.weights[1] > 1e-4).count();
        let geometry = Arc::new(DeformPrimitive {
            vertex_count: influences.len(),
            influences: Some(influences),
            targets: vec![],
        });
        let inverse_bind = rest.into_iter().map(|m| m.inverse()).collect::<Vec<_>>();
        if !inverse_bind.iter().all(|m| m.is_finite()) {
            return Err("invalid inverse bind matrix".into());
        }
        Ok(Self {
            geometry,
            inverse_bind,
            mixed_vertices,
        })
    }
    /// Pose matrices and bind positions must be expressed in the same space.
    pub fn palette(&self, pose: &[Mat4]) -> Result<Vec<Mat4>, String> {
        if pose.len() != self.inverse_bind.len() {
            return Err("pose/bind bone count mismatch".into());
        }
        let matrices: Vec<_> = pose
            .iter()
            .zip(&self.inverse_bind)
            .map(|(p, b)| *p * *b)
            .collect();
        if !matrices.iter().all(|m| m.is_finite()) {
            return Err("non-finite skin palette".into());
        }
        Ok(matrices)
    }
}

#[derive(Default)]
struct Influences([(usize, f32); 4]);
impl Influences {
    fn add(&mut self, bone: usize, value: f32) {
        if value < 0.0001 {
            return;
        }
        let mut entry = (bone, value);
        for slot in &mut self.0 {
            if slot.1 < entry.1 {
                std::mem::swap(slot, &mut entry);
            }
        }
    }
    fn normalized(self) -> Result<VertexInfluence, String> {
        let total = self.0.iter().map(|p| p.1).sum::<f32>();
        if !total.is_finite() || total <= 0. {
            return Err("invalid vertex envelope".into());
        }
        Ok(VertexInfluence {
            joints: self.0.map(|(i, _)| i as u16),
            weights: self.0.map(|(_, w)| w / total),
        })
    }
}

const WHEELS: [&str; 4] = [
    "front_left_wheel",
    "front_right_wheel",
    "rear_left_wheel",
    "rear_right_wheel",
];

fn components(
    positions: &[[f32; 3]],
    indices: &[u32],
    rig: &Rig,
    origins: &[Vec3],
    vehicle: bool,
) -> Result<Vec<VertexInfluence>, String> {
    fn root(links: &mut [usize], mut i: usize) -> usize {
        while links[i] != i {
            links[i] = links[links[i]];
            i = links[i];
        }
        i
    }
    let mut links: Vec<_> = (0..positions.len()).collect();
    for tri in indices.chunks_exact(3) {
        let a = root(&mut links, tri[0] as usize);
        for &i in &tri[1..] {
            let b = root(&mut links, i as usize);
            links[b] = a;
        }
    }
    let mut boxes =
        vec![(Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)); positions.len()];
    for (i, &p) in positions.iter().enumerate() {
        let owner = root(&mut links, i);
        let (lo, hi) = &mut boxes[owner];
        *lo = lo.min(p.into());
        *hi = hi.max(p.into());
    }
    let wheels: Vec<_> = WHEELS
        .iter()
        .filter_map(|name| rig.bone_index(name))
        .collect();
    let mut owners = vec![0usize; positions.len()];
    let mut used = vec![false; origins.len()];
    for (i, &(lo, hi)) in boxes.iter().enumerate() {
        if !lo.is_finite() {
            continue;
        }
        let center = (lo + hi) * 0.5;
        let extent = hi - lo;
        let mut joint = 0;
        if vehicle {
            joint = rig.bone_index("body").unwrap();
            let half_track = (origins[wheels[0]].x - origins[wheels[1]].x).abs() * 0.5;
            let axle_distance = (origins[wheels[0]].z - origins[wheels[2]].z).abs();
            let radius = (origins[joint].y - origins[wheels[0]].y).abs() * 0.76;
            let mut best = f32::INFINITY;
            for &wheel in &wheels {
                let d = (center - origins[wheel]).abs();
                let dyz = d.y.hypot(d.z);
                if d.x < half_track * 0.5
                    && dyz < radius
                    && extent.x < half_track
                    && extent.y < radius * 2.5
                    && extent.z < axle_distance * 0.56
                    && dyz < best
                {
                    best = dyz;
                    joint = wheel;
                }
            }
        } else {
            let mut best = f32::INFINITY;
            for (j, p) in origins.iter().enumerate() {
                let dist = p.distance_squared(center);
                if dist < best {
                    best = dist;
                    joint = j;
                }
            }
        }
        owners[i] = joint;
        if extent.length_squared() > 0. {
            used[joint] = true;
        }
    }
    if vehicle && (!used[rig.bone_index("body").unwrap()] || wheels.iter().any(|&j| !used[j])) {
        return Err("vehicle fit needs separate indexed components for the body and four wheels; check orientation or adjust landmarks".into());
    }
    Ok((0..positions.len())
        .map(|i| VertexInfluence {
            joints: [owners[root(&mut links, i)] as u16, 0, 0, 0],
            weights: [1., 0., 0., 0.],
        })
        .collect())
}
