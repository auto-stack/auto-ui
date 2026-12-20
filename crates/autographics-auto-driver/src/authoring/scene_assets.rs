//! The versioned static scene import profile and its content identities.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use agp::assets::glb::{decode_primitive, DeformAsset, MaterialDef, ModelData};
use agp::assets::node_animation::deformation::DeformAnimation;
use agp::assets::node_animation::Animation;
use agp::assets::{textured::MeshVisual, ImageData};
use agp::renderer::capture::sha256_hex;
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{assets, document, textured_models};

pub const SCENE_ASSET_VERSION: u32 = 1;
const ANIMATED_SCENE_ASSET_VERSION: u32 = 2;
const DEFORMED_SCENE_ASSET_VERSION: u32 = 3;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SceneAssetKey {
    pub root_sha256: String,
    pub subresource_path: String,
    pub format_version: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SceneDependency {
    pub uri: String,
    pub sha256: String,
    pub byte_length: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SceneIdentity {
    pub version: u32,
    pub root_sha256: String,
    pub closure_sha256: String,
    pub byte_length: usize,
    pub dependencies: Vec<SceneDependency>,
}

#[derive(Debug)]
pub struct SceneNode {
    pub key: SceneAssetKey,
    pub label: Option<String>,
    pub parent: Option<usize>,
    pub local: Mat4,
    pub world: Mat4,
    pub primitives: Vec<usize>,
    pub(crate) source_index: usize,
}

#[derive(Debug)]
pub struct ScenePrimitive {
    pub key: SceneAssetKey,
    pub mesh_label: Option<String>,
    pub material: Option<SceneAssetKey>,
}

#[derive(Debug)]
pub struct SceneMaterial {
    pub key: SceneAssetKey,
    pub label: Option<String>,
    pub values: MaterialDef,
}

#[derive(Debug)]
pub struct SceneAsset {
    pub identity: SceneIdentity,
    pub scene: SceneAssetKey,
    pub scene_label: Option<String>,
    pub nodes: Vec<SceneNode>,
    pub primitives: Vec<ScenePrimitive>,
    pub materials: Vec<SceneMaterial>,
    pub model: ModelData,
    pub(crate) animation: Option<Animation>,
    pub(crate) deformation: Option<SceneDeformation>,
    pub(crate) retained_bytes: [usize; 3],
}

#[derive(Debug)]
pub(crate) struct SceneDeformation {
    pub geometry: DeformAsset,
    pub animation: DeformAnimation,
}

impl SceneAsset {
    /// Load and validate the entire closure before returning any candidate.
    pub fn load(asset_root: &Path, path: &str) -> Result<Self, String> {
        Self::load_profile(asset_root, path, false, false)
    }

    pub fn load_animated(asset_root: &Path, path: &str) -> Result<Self, String> {
        Self::load_profile(asset_root, path, true, false)
    }

    pub(crate) fn load_deformable(asset_root: &Path, path: &str) -> Result<Self, String> {
        Self::load_profile(asset_root, path, false, true)
    }

    fn load_profile(asset_root: &Path, path: &str, animated: bool, deformable: bool) -> Result<Self, String> {
        assets::regular_path(asset_root, false)?;
        let root = asset_root
            .canonicalize()
            .map_err(|error| error.to_string())?;
        let source = inside_root(&root, &root, path)?;
        let raw = assets::read_scene_blob(&source)?;
        let mut files = DependencyReader {
            root: &root,
            directory: source.parent().ok_or("invalid: scene directory")?,
            files: BTreeMap::new(),
            bytes: raw.len(),
        };
        let packed;
        let prepared = match source.extension().and_then(|ext| ext.to_str()) {
            Some("glb") => raw.as_slice(),
            Some("gltf") => {
                packed = pack_external_buffers(&raw, &mut files)?;
                &packed
            }
            _ => return Err("unsupported: expected .glb or .gltf scene".into()),
        };

        let plan = if deformable {
            textured_models::inspect_deformable_scene(prepared)?
        } else {
            textured_models::inspect_scene_asset(prepared, animated)?
        };
        let doc = gltf::Gltf::from_slice(prepared).map_err(|error| format!("invalid: {error}"))?;
        let bin = doc.blob.as_deref().ok_or("invalid: missing scene BIN")?;
        let (image_refs, image_raws, _) =
            textured_models::image_inputs(&plan, prepared, deformable, |uri| files.read(uri))?;
        let mut hashes = BTreeSet::new();
        let mut image_bytes = 0usize;
        for image in &image_refs {
            if hashes.insert(&image.sha256) {
                image_bytes += image.width as usize * image.height as usize * 4;
            }
        }
        let deformation = deformable.then(|| plan.deformation(&doc.document, bin)).transpose()?;
        let (deform_cpu, deform_gpu) = deformation.as_ref().map_or((0usize, 0usize), |deform| {
            let gpu = deform.geometry.meshes.iter().flat_map(|mesh| &mesh.primitives).flatten()
                .map(|primitive| primitive.vertex_count * (2 + primitive.targets.len() * 2) * 16)
                .sum::<usize>();
            (deform.geometry.retained_bytes + deform.animation.cpu_bytes, gpu)
        });
        let cpu_bytes = plan.cpu + image_bytes + plan.animation_bytes() + deform_cpu;
        let gpu_bytes = plan.gpu + image_bytes + deform_gpu;
        let limit = if deformable { assets::MAX_SKINNED_GEOMETRY } else { assets::MAX_SCENE_GEOMETRY };
        if cpu_bytes > limit || gpu_bytes > limit
        {
            return Err("resource limit: scene geometry and image union".into());
        }
        let mut decoded = BTreeMap::<String, Arc<ImageData>>::new();
        let mut images = Vec::with_capacity(image_refs.len());
        for (reference, bytes) in image_refs.iter().zip(image_raws) {
            let image = if let Some(image) = decoded.get(&reference.sha256) {
                Arc::clone(image)
            } else {
                let image = Arc::new(agp::assets::png::decode_scene_image(&bytes, &reference.sha256, deformable)?);
                decoded.insert(reference.sha256.clone(), Arc::clone(&image));
                image
            };
            images.push(image);
        }
        let animation = animated.then(|| plan.animation(bin)).transpose()?;
        if let Some(animation) = &animation {
            let mut names = BTreeSet::new();
            if animation.clips.is_empty()
                || animation.clips.iter().any(|clip| clip.name.is_empty() || !names.insert(&clip.name))
            {
                return Err("invalid: animated scene requires nonempty unique clip names".into());
            }
        }
        let version = if deformable {
            DEFORMED_SCENE_ASSET_VERSION
        } else if animated {
            ANIMATED_SCENE_ASSET_VERSION
        } else {
            SCENE_ASSET_VERSION
        };
        let identity = build_identity(version, &raw, &files.files)?;
        let key = |path: String| SceneAssetKey {
            root_sha256: identity.root_sha256.clone(),
            subresource_path: path,
            format_version: version,
        };
        let mut primitives = Vec::new();
        let materials = doc
            .materials()
            .filter_map(|material| {
                let pbr = material.pbr_metallic_roughness();
                Some(SceneMaterial {
                    key: key(format!("materials/{}", material.index()?)),
                    label: material.name().map(str::to_owned),
                    values: MaterialDef {
                        name: material.name().unwrap_or("material").to_owned(),
                        base_color: pbr.base_color_factor(),
                        metallic: pbr.metallic_factor(),
                        roughness: pbr.roughness_factor(),
                    },
                })
            })
            .collect();
        let mut mesh_parts = Vec::new();
        let mut mesh_data = Vec::new();
        for mesh in doc.meshes() {
            let first = mesh_data.len();
            for primitive in mesh.primitives() {
                let path = format!("meshes/{}/primitives/{}", mesh.index(), primitive.index());
                let mut data = decode_primitive(&primitive, |_| Some(bin), path.clone())
                    .map_err(|error| error.to_string())?;
                let material = primitive.material().index();
                let visual = material.and_then(|index| plan.materials.get(index));
                let uv = primitive
                    .reader(|_| Some(bin))
                    .read_tex_coords(0)
                    .map(|coords| coords.into_f32().collect())
                    .unwrap_or_else(|| vec![[0.0; 2]; data.positions.len()]);
                data.visual = Some(MeshVisual {
                    uv,
                    vertex_colors: None,
                    image: visual
                        .and_then(|entry| entry.image)
                        .map(|index| Arc::clone(&images[index])),
                    normal_image: visual
                        .and_then(|entry| entry.normal_image)
                        .map(|index| Arc::clone(&images[index])),
                    normal_scale: visual.map_or(1.0, |entry| entry.normal_scale),
                    metallic_roughness_image: visual
                        .and_then(|entry| entry.mr_image)
                        .map(|index| Arc::clone(&images[index])),
                    occlusion_in_mr: visual.is_some_and(|entry| entry.occlusion_in_mr),
                    emissive_image: visual
                        .and_then(|entry| entry.emissive_image)
                        .map(|index| Arc::clone(&images[index])),
                    emissive_factor: visual.map_or([0.0; 3], |entry| entry.emissive_factor),
                    alpha_mode: visual.map_or(Default::default(), |entry| entry.alpha_mode),
                    sampling: visual.map(|entry| entry.sampling).unwrap_or_default(),
                    double_sided: visual.is_some_and(|entry| entry.double),
                    node_index: usize::MAX,
                    mesh_index: mesh.index(),
                    primitive_index: primitive.index(),
                    world: Mat4::IDENTITY.to_cols_array_2d(),
                });
                primitives.push(ScenePrimitive {
                    key: key(path),
                    mesh_label: mesh.name().map(str::to_owned),
                    material: material.map(|index| key(format!("materials/{index}"))),
                });
                mesh_data.push(data);
            }
            mesh_parts.push(first..mesh_data.len());
        }
        let scene = doc
            .default_scene()
            .or_else(|| doc.scenes().next())
            .ok_or("invalid: scene required")?;
        let scene_path = format!("scenes/{}", scene.index());
        let mut nodes = Vec::<SceneNode>::new();
        let mut pending: Vec<_> = scene.nodes().map(|node| (node, None)).collect();
        pending.reverse();
        while let Some((node, parent)) = pending.pop() {
            let local = Mat4::from_cols_array_2d(&node.transform().matrix());
            let world = parent.map_or(local, |index: usize| nodes[index].world * local);
            let index = nodes.len();
            nodes.push(SceneNode {
                key: key(format!("{scene_path}/nodes/{}", node.index())),
                label: node.name().map(str::to_owned),
                parent,
                local,
                world,
                source_index: node.index(),
                primitives: node
                    .mesh()
                    .map_or_else(Vec::new, |mesh| mesh_parts[mesh.index()].clone().collect()),
            });
            let children: Vec<_> = node.children().collect();
            pending.extend(children.into_iter().rev().map(|child| (child, Some(index))));
        }
        let scene_key = key(scene_path);
        Ok(Self {
            model: ModelData {
                source_sha256: identity.closure_sha256.clone(),
                meshes: mesh_data,
            },
            identity,
            scene: scene_key,
            scene_label: scene.name().map(str::to_owned),
            nodes,
            primitives,
            materials,
            animation,
            deformation,
            retained_bytes: [files.bytes, cpu_bytes, gpu_bytes],
        })
    }

    /// Revalidate raw bytes and dependencies before using a persisted identity.
    pub fn restore(
        asset_root: &Path,
        path: &str,
        expected: &SceneIdentity,
    ) -> Result<Self, String> {
        let candidate = match expected.version {
            SCENE_ASSET_VERSION => Self::load(asset_root, path)?,
            ANIMATED_SCENE_ASSET_VERSION => Self::load_animated(asset_root, path)?,
            DEFORMED_SCENE_ASSET_VERSION => Self::load_deformable(asset_root, path)?,
            _ => return Err("invalid: unsupported scene closure version".into()),
        };
        if &candidate.identity != expected {
            return Err("invalid: persisted scene closure identity differs".into());
        }
        Ok(candidate)
    }

    pub fn select(
        &self,
        label: &str,
        offset: [f32; 3],
    ) -> Result<impl Iterator<Item = (usize, Mat4)> + '_, String> {
        let translation = Mat4::from_translation(Vec3::from(offset));
        let draws: Result<Vec<_>, String> = self.select_parts(label)?.into_iter().map(|(primitive, node)| {
            let world = translation * self.nodes[node].world;
            if !world.is_finite() {
                return Err("invalid: nonfinite scene instance matrix".into());
            }
            Ok((primitive, world))
        }).collect();
        Ok(draws?.into_iter())
    }

    pub(crate) fn select_parts(&self, label: &str) -> Result<Vec<(usize, usize)>, String> {
        let mut matches = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.label.as_deref() == Some(label));
        let (index, _) = matches
            .next()
            .ok_or_else(|| format!("invalid: scene has no node named {label:?}"))?;
        if matches.next().is_some() {
            return Err(format!("invalid: scene node name {label:?} is ambiguous"));
        }
        let mut subtree = BTreeSet::from([index]);
        let mut draws = Vec::new();
        for (child, node) in self.nodes.iter().enumerate().skip(index) {
            if child != index && !node.parent.is_some_and(|parent| subtree.contains(&parent)) {
                break;
            }
            subtree.insert(child);
            draws.extend(node.primitives.iter().map(|&primitive| (primitive, child)));
        }
        if draws.is_empty() {
            return Err(format!("invalid: scene node {label:?} has no mesh"));
        }
        Ok(draws)
    }

    pub(crate) fn animation_node(&self, node: usize) -> usize {
        self.nodes[node].source_index
    }
}

struct DependencyReader<'a> {
    root: &'a Path,
    directory: &'a Path,
    files: BTreeMap<String, Arc<[u8]>>,
    bytes: usize,
}

impl DependencyReader<'_> {
    fn read(&mut self, uri: &str) -> Result<Arc<[u8]>, String> {
        if let Some(existing) = self.files.get(uri) {
            return Ok(Arc::clone(existing));
        }
        if self.files.len() >= assets::MAX_ASSETS {
            return Err("resource limit: scene dependency count".into());
        }
        let path = inside_root(self.root, self.directory, uri)?;
        let bytes: Arc<[u8]> = assets::read_blob(&path)?.into();
        self.bytes += bytes.len();
        if self.bytes > assets::MAX_RAW_TOTAL {
            return Err("resource limit: scene dependency bytes".into());
        }
        self.files.insert(uri.to_owned(), Arc::clone(&bytes));
        Ok(bytes)
    }
}

fn inside_root(root: &Path, directory: &Path, path: &str) -> Result<PathBuf, String> {
    if path.is_empty()
        || path.len() > 256
        || path
            .chars()
            .any(|c| c.is_control() || "\\:%?#\"<>|*".contains(c))
        || path.split('/').any(|part| {
            let device = part.split('.').next().unwrap_or("").to_ascii_uppercase();
            part.is_empty()
                || matches!(part, "." | "..")
                || part.ends_with([' ', '.'])
                || matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                || ((device.starts_with("COM") || device.starts_with("LPT"))
                    && matches!(
                        &device[3..],
                        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                    ))
        })
    {
        return Err(format!(
            "unsupported: local asset path inside root required: {path:?}"
        ));
    }
    let candidate = directory.join(path);
    assets::regular_path(&candidate, false)?;
    let canonical = candidate
        .canonicalize()
        .map_err(|error| format!("io: {path}: {error}"))?;
    if !canonical.starts_with(root) {
        return Err(format!("unsupported: asset path escapes root: {path:?}"));
    }
    Ok(canonical)
}

fn pack_external_buffers(raw: &[u8], files: &mut DependencyReader<'_>) -> Result<Vec<u8>, String> {
    if raw.len() > assets::MAX_JSON {
        return Err("resource limit: glTF JSON 1MiB".into());
    }
    let mut json = document::unique_json(raw)?;
    assets::reject_features(&json)?;
    let buffers = json["buffers"]
        .as_array()
        .filter(|buffers| !buffers.is_empty())
        .ok_or("invalid: external glTF buffers required")?;
    if buffers.len() > assets::MAX_ASSETS {
        return Err("resource limit: glTF buffer count".into());
    }
    let mut addresses = Vec::new();
    let mut bin = Vec::new();
    for buffer in buffers {
        let uri = buffer["uri"]
            .as_str()
            .ok_or("unsupported: local external buffer required")?;
        let bytes = files.read(uri)?;
        let length = number(&buffer["byteLength"], "buffer byteLength")?;
        if length == 0 || length != bytes.len() {
            return Err(format!("invalid: buffer {uri:?} length"));
        }
        bin.resize((bin.len() + 3) & !3, 0);
        addresses.push((bin.len(), length));
        if bin.len() + length > assets::MAX_RAW_TOTAL {
            return Err("resource limit: expanded buffer bytes".into());
        }
        bin.extend_from_slice(&bytes);
    }
    let views = json["bufferViews"]
        .as_array_mut()
        .ok_or("invalid: bufferViews required")?;
    for view in views {
        let index = number(&view["buffer"], "bufferView buffer")?;
        let (base, buffer_length) = *addresses
            .get(index)
            .ok_or("invalid: bufferView buffer index")?;
        let offset = view
            .get("byteOffset")
            .map_or(Ok(0), |n| number(n, "bufferView byteOffset"))?;
        let length = number(&view["byteLength"], "bufferView byteLength")?;
        if offset
            .checked_add(length)
            .is_none_or(|end| end > buffer_length)
        {
            return Err("invalid: bufferView exceeds its original external buffer".into());
        }
        view["buffer"] = json!(0);
        view["byteOffset"] = json!(base + offset);
    }
    json["buffers"] = json!([{ "byteLength": bin.len() }]);
    let mut json = serde_json::to_vec(&json).map_err(|error| error.to_string())?;
    json.resize((json.len() + 3) & !3, b' ');
    bin.resize((bin.len() + 3) & !3, 0);
    let total = 28 + json.len() + bin.len();
    let mut packed = Vec::with_capacity(total);
    packed.extend_from_slice(b"glTF");
    packed.extend_from_slice(&2_u32.to_le_bytes());
    packed.extend_from_slice(&(total as u32).to_le_bytes());
    packed.extend_from_slice(&(json.len() as u32).to_le_bytes());
    packed.extend_from_slice(b"JSON");
    packed.extend(json);
    packed.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    packed.extend_from_slice(b"BIN\0");
    packed.extend(bin);
    Ok(packed)
}

fn number(value: &Value, field: &str) -> Result<usize, String> {
    value
        .as_u64()
        .and_then(|value| value.try_into().ok())
        .ok_or_else(|| format!("invalid: {field}"))
}

fn build_identity(
    version: u32,
    raw: &[u8],
    files: &BTreeMap<String, Arc<[u8]>>,
) -> Result<SceneIdentity, String> {
    let root_sha256 = sha256_hex(raw);
    let dependencies: Vec<_> = files
        .iter()
        .map(|(uri, bytes)| SceneDependency {
            uri: uri.clone(),
            sha256: sha256_hex(bytes),
            byte_length: bytes.len(),
        })
        .collect();
    let payload =
        serde_json::to_vec(&(version, &root_sha256, raw.len(), &dependencies))
            .map_err(|error| error.to_string())?;
    Ok(SceneIdentity {
        version,
        root_sha256,
        closure_sha256: sha256_hex(&payload),
        byte_length: raw.len(),
        dependencies,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use agp::assets::textured::AlphaModeDef;

    #[test]
    fn scene_asset_admits_multimap_pbr_glb_with_mask_doublesided_and_emissive() {
        let png = agp::assets::encode_png_rgba(2, 2, &[200, 120, 80, 180].repeat(4)).unwrap();
        let positions: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let normals: [f32; 9] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
        let uvs: [f32; 6] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
        let indices: [u16; 3] = [0, 1, 2];

        let mut bin = Vec::new();
        let mut push_aligned = |slice: &[u8]| -> (usize, usize) {
            let off = bin.len();
            bin.extend_from_slice(slice);
            while bin.len() % 4 != 0 {
                bin.push(0);
            }
            (off, slice.len())
        };
        let (p_off, p_len) = push_aligned(unsafe {
            std::slice::from_raw_parts(positions.as_ptr() as *const u8, positions.len() * 4)
        });
        let (n_off, n_len) = push_aligned(unsafe {
            std::slice::from_raw_parts(normals.as_ptr() as *const u8, normals.len() * 4)
        });
        let (u_off, u_len) = push_aligned(unsafe {
            std::slice::from_raw_parts(uvs.as_ptr() as *const u8, uvs.len() * 4)
        });
        let (i_off, i_len) = push_aligned(unsafe {
            std::slice::from_raw_parts(indices.as_ptr() as *const u8, indices.len() * 2)
        });
        let (img_off, img_len) = push_aligned(&png);

        let doc = json!({
            "asset": { "version": "2.0" },
            "scene": 0,
            "scenes": [{ "nodes": [0] }],
            "nodes": [{ "name": "hero", "mesh": 0 }],
            "buffers": [{ "byteLength": bin.len() }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": p_off, "byteLength": p_len },
                { "buffer": 0, "byteOffset": n_off, "byteLength": n_len },
                { "buffer": 0, "byteOffset": u_off, "byteLength": u_len },
                { "buffer": 0, "byteOffset": i_off, "byteLength": i_len },
                { "buffer": 0, "byteOffset": img_off, "byteLength": img_len }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0.0, 0.0, 0.0], "max": [1.0, 1.0, 0.0] },
                { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3" },
                { "bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC2" },
                { "bufferView": 3, "componentType": 5123, "count": 3, "type": "SCALAR" }
            ],
            "images": [{ "bufferView": 4, "mimeType": "image/png" }],
            "textures": [{ "source": 0 }],
            "materials": [{
                "name": "PBR",
                "doubleSided": true,
                "alphaMode": "MASK",
                "alphaCutoff": 0.4,
                "emissiveFactor": [0.2, 0.6, 0.9],
                "pbrMetallicRoughness": {
                    "baseColorTexture": { "index": 0 },
                    "metallicRoughnessTexture": { "index": 0 }
                },
                "normalTexture": { "index": 0, "scale": 1.25 },
                "emissiveTexture": { "index": 0 }
            }],
            "meshes": [{
                "name": "mesh0",
                "primitives": [{
                    "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 },
                    "indices": 3,
                    "material": 0
                }]
            }]
        });
        let mut json_bytes = serde_json::to_vec(&doc).unwrap();
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }
        let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2_u32.to_le_bytes());
        glb.extend_from_slice(&(total as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin);

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_pbr_scene_asset_{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pbr.glb"), &glb).unwrap();

        let loaded = SceneAsset::load(&dir, "pbr.glb").unwrap();
        let vis = loaded.model.meshes[0].visual.as_ref().unwrap();
        assert!(vis.image.is_some());
        assert!(vis.normal_image.is_some());
        assert!(vis.metallic_roughness_image.is_some());
        assert!(vis.emissive_image.is_some());
        assert!((vis.normal_scale - 1.25).abs() < 1e-5);
        assert_eq!(vis.emissive_factor, [0.2, 0.6, 0.9]);
        assert!(vis.double_sided);
        assert_eq!(vis.alpha_mode, AlphaModeDef::Mask(0.4));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
