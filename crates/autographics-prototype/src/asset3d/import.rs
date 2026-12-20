//! CPU import for local glTF 2.0 assets. Meshes stay in their original local
//! coordinates. Sample the animation with no clip to obtain the rest worlds.
//! Use the UV-preserving mesh upload and supply the material base color once
//! per instance. Textures are owned by `maps`, separate from the vertex data.
mod af9;
mod files;
mod material;
#[cfg(test)]
mod tests;

use super::motion_budget::library;
use crate::{
    assets::{
        glb::{decode_primitive, DeformAsset},
        node_animation::deformation::{DeformAnimation, DeformPhase, DeformPose},
        MaterialDef, MeshData, ModelData,
    },
    render3d::MaterialMaps,
};
use files::{number, Files};
use glam::Vec3;
use gltf::{
    accessor::{DataType, Dimensions},
    Document, Semantic,
};
use serde_json::{json, Value};
use std::{ops::Range, path::Path, sync::Arc};

#[derive(Clone, Debug)]
pub struct ImportedNode {
    pub name: String,
    pub parent: Option<usize>,
    /// Indices into both `model.meshes` and `maps`. Empty outside the active scene.
    pub primitives: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct ImportedModel {
    pub model: ModelData,
    /// Indexed by glTF node number, including inactive nodes and joints.
    pub nodes: Vec<ImportedNode>,
    pub geometry: DeformAsset,
    /// Embedded clips and rest pose. Use clip_names/sample_phase for both
    /// ordinary glTF and a shared motion library.
    pub animation: DeformAnimation,
    pub(crate) motion: Option<Arc<library::Library>>,
    pub maps: Vec<MaterialMaps>,
    pub(crate) skin_scatter: Vec<bool>,
    pub(crate) eye_optics: Vec<bool>,
    pub(crate) dermis: Vec<bool>,
    pub(crate) cornea_v2: Vec<bool>,
    pub(crate) morph_names: Vec<Option<Value>>,
    pub(crate) surface: Vec<(bool, bool, bool)>,
    /// Project-relative paths including the source document.
    pub dependencies: Vec<String>,
    /// Unique RGBA8 image bindings including all mip levels.
    pub texture_bytes: u64,
}

impl ImportedModel {
    pub fn clip_names(&self) -> impl Iterator<Item = &str> {
        self.animation
            .clips
            .iter()
            .chain(
                self.motion
                    .iter()
                    .flat_map(|m| m.actions.iter().map(|a| &a.clips[0])),
            )
            .map(|c| c.name.as_str())
    }

    pub fn sample_phase(&self, mut phase: DeformPhase) -> Result<DeformPose, String> {
        let animation = if let (Some(motion), Some(i)) = (&self.motion, phase.clip) {
            phase.clip = Some(0);
            motion.actions.get(i).ok_or("invalid motion clip ordinal")?
        } else {
            &self.animation
        };
        animation.sample(phase, None, 0.)
    }
}

pub fn load(root: &Path, source: &str) -> Result<ImportedModel, String> {
    load_with_base(root, source, None)
}

/// An AF9 patch can only reference an explicit project-local template.
pub fn load_with_base(root: &Path, source: &str, template: Option<&str>) -> Result<ImportedModel, String> {
    let base = source
        .strip_suffix(".agemotion")
        .map(|stem| format!("{stem}.glb"));
    let mut files = Files::new(root, base.as_deref().unwrap_or(source))?;
    let (mut raw, bin) = files.document(template)?;
    let doc = document(&mut raw)?;
    check_layout(&doc)?;
    let geometry = DeformAsset::decode(&doc, &bin).map_err(|e| e.to_string())?;
    let animation = DeformAnimation::from_parts(&raw, &bin, &geometry)?;
    let motion = if base.is_some() {
        let (model, bytes) = files.motion_pair()?;
        Some(Arc::new(library::decode(&bytes, &model, &raw, &geometry)?))
    } else {
        None
    };
    let mut images = material::Images::read(&doc, &bin, &mut files)?;
    let mut meshes = Vec::new();
    let mut maps = Vec::new();
    let mut skin_scatter = Vec::new();
    let mut eye_optics = Vec::new();
    let mut dermis = Vec::new();
    let mut cornea_v2 = Vec::new();
    let morph_names = array(&raw, "meshes")?.iter()
        .map(|mesh| mesh["extras"].get("targetNames").cloned()).collect();
    let mut surface = Vec::new();
    let mut ranges = Vec::new();
    for mesh in doc.meshes() {
        let start = meshes.len();
        for p in mesh.primitives() {
            let name = format!("meshes/{}/primitives/{}", mesh.index(), p.index());
            let mut data = if p.get(&Semantic::Normals).is_some() {
                decode_primitive(&p, |_| Some(&bin), name).map_err(|e| e.to_string())?
            } else {
                smooth_mesh(&p, &bin, name)?
            };
            if data.positions.len() != data.normals.len()
                || data
                    .positions
                    .iter()
                    .chain(&data.normals)
                    .flatten()
                    .any(|x| !x.is_finite())
                || data
                    .indices
                    .iter()
                    .any(|&i| i as usize >= data.positions.len())
            {
                return Err(format!("invalid geometry at {}", data.name));
            }
            maps.push(material::attach(
                &mut data,
                mesh.index(),
                &p,
                &raw,
                &bin,
                &mut images,
            )?);
            skin_scatter.push(
                p.material()
                    .index()
                    .is_some_and(|i| raw["materials"][i]["extras"]["age_skin_scatter"] == true),
            );
            let extras = p.material().index().map(|i| &raw["materials"][i]["extras"]);
            let complexion = extras.is_some_and(|x| x["age_complexion_v1"] == true);
            let groom = extras.is_some_and(|x| x["age_groom_v1"] == true);
            let closeup = match extras.and_then(|x| x.get("age_skin_closeup_v1")) {
                Some(v) => v.as_bool().ok_or("expected boolean age_skin_closeup_v1")?,
                None => false,
            };
            if closeup {
                let pbr = p.material().pbr_metallic_roughness();
                if complexion || groom || pbr.metallic_factor() != 0.0
                    || pbr.metallic_roughness_texture().is_none()
                {
                    return Err("age_skin_closeup_v1 needs a dielectric ORM material without portrait atlas flags".into());
                }
            }
            let eye = match extras.and_then(|x| x.get("age_eye_optics_v1")) {
                Some(v) => v.as_bool().ok_or("expected boolean age_eye_optics_v1")?,
                None => false,
            };
            if eye && !closeup {
                return Err("age_eye_optics_v1 requires age_skin_closeup_v1".into());
            }
            eye_optics.push(eye);
            let skin_layer = match extras.and_then(|x| x.get("age_dermis_v1")) {
                Some(v) => v.as_bool().ok_or("expected boolean age_dermis_v1")?,
                None => false,
            };
            if skin_layer && !closeup {
                return Err("age_dermis_v1 requires age_skin_closeup_v1".into());
            }
            dermis.push(skin_layer);
            let cornea = match extras.and_then(|x| x.get("age_cornea_v2")) {
                Some(v) => v.as_bool().ok_or("expected boolean age_cornea_v2")?,
                None => false,
            };
            if cornea && !(eye && skin_layer) {
                return Err("age_cornea_v2 requires age_eye_optics_v1 and age_dermis_v1".into());
            }
            cornea_v2.push(cornea);
            surface.push((complexion, groom, closeup));
            meshes.push(data);
        }
        ranges.push(start..meshes.len());
    }
    let nodes = scene_nodes(&doc, &ranges)?;
    let (source_sha256, dependencies) = files.identity();
    let texture_bytes = material::mip_bytes(&maps);
    Ok(ImportedModel {
        model: ModelData {
            source_sha256,
            meshes,
        },
        nodes,
        geometry,
        animation,
        motion,
        maps,
        skin_scatter,
        eye_optics,
        dermis,
        cornea_v2,
        morph_names,
        surface,
        dependencies,
        texture_bytes,
    })
}

fn array<'a>(object: &'a Value, name: &str) -> Result<&'a [Value], String> {
    match object.get(name) {
        None => Ok(&[]),
        Some(Value::Array(rows)) => Ok(rows),
        _ => Err(format!("invalid glTF array '{name}'")),
    }
}

pub(super) fn document(raw: &mut Value) -> Result<Document, String> {
    for (key, limit) in [
        ("nodes", 512),
        ("meshes", 2048),
        ("accessors", 16384),
        ("bufferViews", 16384),
        ("images", 64),
        ("materials", 1024),
        ("animations", 16),
        ("skins", 512),
    ] {
        if array(raw, key)?.len() > limit {
            return Err(format!("glTF exceeds {limit} {key}"));
        }
    }
    // The typed validator inspects the referenced POSITION min/max directly.
    let accessors = array(raw, "accessors")?;
    let mut primitives = 0;
    for mesh in array(raw, "meshes")? {
        for p in array(mesh, "primitives")? {
            primitives += 1;
            if primitives > 4096 || number(&p["attributes"]["POSITION"])? >= accessors.len() {
                return Err("missing POSITION accessor or over 4096 primitives".into());
            }
        }
    }
    for image in array(raw, "images")? {
        match (image.get("uri"), image.get("bufferView")) {
            (Some(Value::String(_)), None) => (),
            (None, Some(v))
                if number(v)? < array(raw, "bufferViews")?.len()
                    && image["mimeType"].is_string() =>
            {
                ()
            }
            _ => return Err("expected one local image URI or a buffer view with MIME type".into()),
        }
    }
    // glTF names are optional. AGE uses unique nonempty clip names for playback.
    if let Some(clips) = raw.get_mut("animations").and_then(Value::as_array_mut) {
        for (i, clip) in clips.iter_mut().enumerate() {
            if !clip.is_object() {
                return Err("invalid animation".into());
            }
            if clip.get("name").is_none() || clip["name"] == "" {
                clip["name"] = json!(format!("animation_{i}"));
            }
        }
    }
    let json = serde_json::from_value(raw.clone()).map_err(|e| format!("invalid glTF: {e}"))?;
    Document::from_json(json).map_err(|e| format!("invalid glTF: {e}"))
}

pub(super) fn check_layout(doc: &Document) -> Result<(), String> {
    use DataType::{F32, U16, U32, U8};
    use Dimensions::{Scalar, Vec2, Vec3, Vec4};
    for a in doc.accessors() {
        let view = a.view().ok_or("dense accessors require a buffer view")?;
        let stride = view.stride().unwrap_or(a.size());
        let end = a
            .count()
            .checked_sub(1)
            .and_then(|n| n.checked_mul(stride))
            .and_then(|n| n.checked_add(a.size()))
            .and_then(|n| n.checked_add(a.offset()));
        if a.sparse().is_some() || stride < a.size() || end.is_none_or(|n| n > view.length()) {
            return Err(format!("invalid or sparse accessor {}", a.index()));
        }
    }
    let (mut vertices, mut indices) = (0, 0);
    for mesh in doc.meshes() {
        for p in mesh.primitives() {
            if p.mode() != gltf::mesh::Mode::Triangles {
                return Err("only triangle lists are supported".into());
            }
            let n = p
                .get(&Semantic::Positions)
                .ok_or("missing POSITION")?
                .count();
            let count = p.indices().map_or(n, |a| a.count());
            if n > 1_000_000 - vertices || count > 3_000_000 - indices || count % 3 != 0 {
                return Err("expected triangles with at most 1M vertices and 3M indices".into());
            }
            vertices += n;
            indices += count;
            if p.indices().is_some_and(|a| {
                a.dimensions() != Scalar
                    || a.normalized()
                    || !matches!(a.data_type(), U8 | U16 | U32)
            }) {
                return Err("invalid triangle indices".into());
            }
            for (key, a) in p.attributes() {
                let float = a.data_type() == F32 && !a.normalized();
                let unorm = matches!(a.data_type(), U8 | U16) && a.normalized();
                let dim = a.dimensions();
                let valid = match &key {
                    Semantic::Positions | Semantic::Normals => dim == Vec3 && float,
                    Semantic::Tangents => dim == Vec4 && float,
                    Semantic::TexCoords(_) => dim == Vec2 && (float || unorm),
                    Semantic::Colors(_) => matches!(dim, Vec3 | Vec4) && (float || unorm),
                    Semantic::Weights(0) => dim == Vec4 && (float || unorm),
                    Semantic::Joints(0) => {
                        dim == Vec4 && !a.normalized() && matches!(a.data_type(), U8 | U16)
                    }
                    _ => false,
                };
                if !valid || a.count() != n {
                    return Err(format!("invalid glTF attribute {key:?}"));
                }
            }
            for morph in p.morph_targets() {
                if morph.tangents().is_some() {
                    return Err("unsupported morph tangents".into());
                }
                for a in [morph.positions(), morph.normals()].into_iter().flatten() {
                    if a.data_type() != F32
                        || a.dimensions() != Vec3
                        || a.normalized()
                        || a.count() != n
                    {
                        return Err("invalid morph accessor".into());
                    }
                }
            }
        }
    }
    Ok(())
}

/// Missing normals share an area-weighted average across each indexed vertex.
/// Keeping the original topology preserves the order of skin and morph rows.
fn smooth_mesh(p: &gltf::Primitive<'_>, bin: &[u8], name: String) -> Result<MeshData, String> {
    let reader = p.reader(|_| Some(bin));
    let positions: Vec<_> = reader
        .read_positions()
        .ok_or("unreadable POSITION")?
        .collect();
    let indices: Vec<_> = match reader.read_indices() {
        Some(rows) => rows.into_u32().collect(),
        None => (0..positions.len() as u32).collect(),
    };
    if indices.iter().any(|&i| i as usize >= positions.len()) {
        return Err("index outside mesh".into());
    }
    let mut sums = vec![Vec3::ZERO; positions.len()];
    for tri in indices.chunks_exact(3) {
        let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| Vec3::from_array(positions[i as usize]));
        let normal = (b - a).cross(c - a);
        for &i in tri {
            sums[i as usize] += normal;
        }
    }
    let normals = sums
        .into_iter()
        .map(|n| n.try_normalize().unwrap_or(Vec3::Y).to_array())
        .collect();
    let mat = p.material();
    let pbr = mat.pbr_metallic_roughness();
    Ok(MeshData {
        name,
        positions,
        indices,
        normals,
        visual: None,
        material: MaterialDef {
            name: mat.name().unwrap_or_default().to_owned(),
            base_color: pbr.base_color_factor(),
            metallic: pbr.metallic_factor(),
            roughness: pbr.roughness_factor(),
        },
    })
}

fn scene_nodes(doc: &Document, ranges: &[Range<usize>]) -> Result<Vec<ImportedNode>, String> {
    let scene = doc
        .default_scene()
        .or_else(|| doc.scenes().next())
        .ok_or("missing glTF scene")?;
    let mut nodes: Vec<_> = doc
        .nodes()
        .map(|node| ImportedNode {
            name: node
                .name()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("node_{}", node.index())),
            parent: None,
            primitives: Vec::new(),
        })
        .collect();
    for node in doc.nodes() {
        for child in node.children() {
            if nodes[child.index()].parent.replace(node.index()).is_some() {
                return Err("a glTF node cannot have multiple parents".into());
            }
        }
    }
    let mut active = vec![false; nodes.len()];
    let mut pending: Vec<_> = scene.nodes().collect();
    if pending.iter().any(|n| nodes[n.index()].parent.is_some()) {
        return Err("glTF scene root must not have a parent".into());
    }
    while let Some(node) = pending.pop() {
        if std::mem::replace(&mut active[node.index()], true) {
            return Err("duplicate scene node".into());
        }
        if let Some(mesh) = node.mesh() {
            nodes[node.index()].primitives = ranges[mesh.index()].clone().collect();
        }
        pending.extend(node.children());
    }
    if nodes.iter().all(|n| n.primitives.is_empty()) {
        return Err("empty glTF scene".into());
    }
    Ok(nodes)
}
