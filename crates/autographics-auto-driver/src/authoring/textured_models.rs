//! PLAN-005 explicit GLB/PNG closures. Only this module resolves image URIs;
//! the general GLB decoder receives geometry-only, admitted scratch, never paths.
use super::assets::{self, Asset, AssetRef, Registry};
use agp::assets::{
    textured::{MeshVisual, Sampling},
    ImageData,
};
use glam::Mat4;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
};

/// All original roots and external images share one raw-content pool. A full
/// pool can still compare/reuse duplicates with only a bounded read buffer.
pub(super) struct RawPool {
    known: BTreeMap<String, Arc<[u8]>>,
}
impl RawPool {
    pub(super) fn new(r: &Registry) -> Self {
        let mut known = BTreeMap::new();
        for a in r.values() {
            known.insert(a.identity.sha256.clone(), a.bytes.clone());
            for (k, b) in &a.dependencies {
                known.insert(k.clone(), b.clone());
            }
        }
        Self { known }
    }
    pub(super) fn read(&mut self, path: &Path) -> Result<Arc<[u8]>, String> {
        assets::regular_path(path, false)?;
        let file = std::fs::File::open(path).map_err(|e| format!("io: {}: {e}", path.display()))?;
        let meta = file.metadata().map_err(|e| format!("io: {e}"))?;
        if !meta.is_file() {
            return Err("unsupported: regular asset file required".into());
        }
        let length = usize::try_from(meta.len()).map_err(|_| "resource limit: raw length")?;
        if length > assets::MAX_RAW {
            return Err("resource limit: asset 8MiB".into());
        }
        let remaining =
            assets::MAX_RAW_TOTAL.saturating_sub(self.known.values().map(|b| b.len()).sum());
        let capture = self.known.len() < assets::MAX_ASSETS && length <= remaining;
        let mut candidates: Vec<_> = self
            .known
            .values()
            .filter(|b| b.len() == length)
            .cloned()
            .collect();
        if !capture && candidates.is_empty() {
            return Err("resource limit: raw union before snapshot".into());
        }
        let mut bytes = if capture {
            Vec::with_capacity(length)
        } else {
            Vec::new()
        };
        let mut file = file.take(assets::MAX_RAW as u64 + 1);
        let mut at = 0;
        let mut chunk = [0u8; 65536];
        loop {
            let n = file.read(&mut chunk).map_err(|e| format!("io: {e}"))?;
            if n == 0 {
                break;
            }
            let end = at + n;
            if end > length {
                return Err("conflict: raw file length changed".into());
            }
            candidates.retain(|b| b.get(at..end) == Some(&chunk[..n]));
            if capture {
                bytes.extend_from_slice(&chunk[..n]);
            } else if candidates.is_empty() {
                return Err("resource limit: unique raw union before snapshot".into());
            }
            at = end;
        }
        if at != length {
            return Err("conflict: raw file truncated".into());
        }
        if let Some(b) = candidates.into_iter().next() {
            return Ok(b);
        }
        let id = sha(&bytes);
        let b: Arc<[u8]> = bytes.into();
        self.known.insert(id, b.clone());
        Ok(b)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageRef {
    pub source: String,
    pub sha256: String,
    pub byte_length: usize,
    pub width: u32,
    pub height: u32,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Closure {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub node_animation: bool,
    pub id: String,
    pub images: Vec<ImageRef>,
}
fn sha(b: &[u8]) -> String {
    agp::renderer::capture::sha256_hex(b)
}
fn valid_sha(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn closure_id(root: &str, len: usize, images: &[ImageRef], animated: bool) -> String {
    let profile = if animated {
        "autographics.node_animation3d/1"
    } else {
        "autographics.textured/1"
    };
    sha(&serde_json::to_vec(&(profile, root, len, images)).unwrap())
}
pub fn validate_ref(a: &AssetRef) -> Result<(), String> {
    if let Some(c) = &a.closure {
        if a.format != "glb"
            || (c.images.is_empty() && !c.node_animation)
            || c.images.len() > 8
            || c.id != closure_id(&a.sha256, a.byte_length, &c.images, c.node_animation)
        {
            return Err("invalid: model closure identity".into());
        }
        for i in &c.images {
            if let Some(u) = i.source.strip_prefix("uri:") {
                uri(u)?;
            } else if let Some(v) = i.source.strip_prefix("view:") {
                if v.parse::<usize>().ok().is_none_or(|n| n.to_string() != v) {
                    return Err("invalid: model image view edge".into());
                }
            } else {
                return Err("invalid: model image source edge".into());
            }
            if !valid_sha(&i.sha256)
                || i.byte_length == 0
                || i.byte_length > assets::MAX_RAW
                || i.width == 0
                || i.height == 0
                || i.width > 2048
                || i.height > 2048
            {
                return Err("invalid: model image identity".into());
            }
        }
        let sources: BTreeSet<_> = c.images.iter().map(|i| i.source.as_str()).collect();
        if sources.len() != c.images.len() {
            return Err("invalid: duplicate model image edge".into());
        }
    }
    Ok(())
}
fn json(bytes: &[u8]) -> Result<(Value, usize), String> {
    bounded_json(bytes, assets::MAX_RAW)
}

fn bounded_json(bytes: &[u8], max_raw: usize) -> Result<(Value, usize), String> {
    if bytes.len() > max_raw {
        return Err("resource limit: GLB 8MiB".into());
    }
    if bytes.len() < 28
        || bytes[..4] != *b"glTF"
        || u32::from_le_bytes(bytes[4..8].try_into().unwrap()) != 2
        || u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize != bytes.len()
    {
        return Err("invalid: GLB header".into());
    }
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    if n > assets::MAX_JSON {
        return Err("resource limit: GLB JSON 1MiB".into());
    }
    let end = 20 + n;
    if n % 4 != 0
        || end + 8 > bytes.len()
        || bytes[16..20] != *b"JSON"
        || bytes[end + 4..end + 8] != [b'B', b'I', b'N', 0]
        || u32::from_le_bytes(bytes[end..end + 4].try_into().unwrap()) as usize
            != bytes.len() - end - 8
    {
        return Err("invalid: GLB chunks".into());
    }
    Ok((super::document::unique_json(&bytes[20..end])?, end))
}
pub fn is_textured(bytes: &[u8]) -> Result<bool, String> {
    let (j, _) = json(bytes)?;
    Ok(j.get("images")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
        || j.get("textures")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty()))
}
fn uri(s: &str) -> Result<(), String> {
    uri_with_ext(s, false)
}
fn uri_scene(s: &str) -> Result<(), String> {
    uri_with_ext(s, true)
}
fn uri_with_ext(s: &str, allow_jpeg: bool) -> Result<(), String> {
    let lower_ok = s.ends_with(".png")
        || (allow_jpeg && (s.ends_with(".jpg") || s.ends_with(".jpeg")));
    if s.is_empty()
        || s.len() > 256
        || !lower_ok
        || !s.is_ascii()
        || s.bytes().any(|b| {
            b < 32
                || matches!(
                    b,
                    b'\\' | b':' | b'%' | b'?' | b'#' | b'"' | b'<' | b'>' | b'|' | b'*'
                )
        })
        || s.split('/')
            .any(|p| p.is_empty() || p == "." || p == ".." || p.ends_with([' ', '.']))
    {
        return Err("unsupported: local relative image URI required".into());
    }
    for p in s.split('/') {
        let stem = p.split('.').next().unwrap_or("").to_ascii_uppercase();
        if ["CON", "AUX", "PRN", "NUL"].contains(&stem.as_str())
            || (stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && matches!(stem.as_bytes()[3], b'1'..=b'9'))
        {
            return Err("unsupported: device image URI".into());
        }
    }
    Ok(())
}
fn uint(v: &Value, name: &str) -> Result<usize, String> {
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| format!("invalid: {name}"))
}
fn array<'a>(j: &'a Value, k: &str) -> Result<&'a Vec<Value>, String> {
    j.get(k)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("invalid: {k} array"))
}
fn extensions(v: &Value, path: &str) -> Result<(), String> {
    match v {
        Value::Object(m) => {
            for (k, v) in m {
                if k == "extras" {
                    continue;
                }
                if k == "extensions" {
                    let parts: Vec<_> = path.split('/').collect();
                    if !(parts.len() == 5
                        && parts[0].is_empty()
                        && parts[1] == "materials"
                        && parts[2].parse::<usize>().is_ok()
                        && parts[3] == "pbrMetallicRoughness"
                        && parts[4] == "baseColorTexture")
                    {
                        return Err("unsupported: extension location".into());
                    }
                    let m = v.as_object().ok_or("invalid: extensions object")?;
                    if m.keys().any(|s| s != "KHR_texture_transform") {
                        return Err("unsupported: texture extension".into());
                    }
                } else if k == "extensionsUsed" || k == "extensionsRequired" {
                    if !path.is_empty() {
                        return Err("unsupported: extension declaration location".into());
                    }
                    if v.as_array()
                        .is_none_or(|a| a.iter().any(|s| s != "KHR_texture_transform"))
                    {
                        return Err("unsupported: required/used extension".into());
                    }
                } else {
                    extensions(v, &format!("{path}/{k}"))?;
                }
            }
        }
        Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                extensions(v, &format!("{path}/{i}"))?;
            }
        }
        _ => {}
    }
    Ok(())
}
fn strip_extensions(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.remove("extensions");
            m.remove("extensionsUsed");
            m.remove("extensionsRequired");
            for (k, v) in m {
                if k != "extras" {
                    strip_extensions(v);
                }
            }
        }
        Value::Array(a) => {
            for v in a {
                strip_extensions(v);
            }
        }
        _ => {}
    }
}
const BENIGN_SCENE_EXTENSIONS: &[&str] = &[
    "KHR_texture_transform",
    "KHR_materials_ior",
    "KHR_materials_specular",
    "KHR_materials_emissive_strength",
    "KHR_materials_unlit",
];

fn extensions_scene(v: &Value, path: &str) -> Result<(), String> {
    match v {
        Value::Object(m) => {
            for (k, v) in m {
                if k == "extras" {
                    continue;
                }
                if k == "extensions" {
                    let obj = v.as_object().ok_or("invalid: extensions object")?;
                    if obj.keys().any(|s| !BENIGN_SCENE_EXTENSIONS.contains(&s.as_str())) {
                        return Err("unsupported: scene extension".into());
                    }
                } else if k == "extensionsUsed" {
                    if !path.is_empty() {
                        return Err("unsupported: extension declaration location".into());
                    }
                    if v.as_array()
                        .is_none_or(|a| a.iter().any(|s| s.as_str().is_none_or(|name| !BENIGN_SCENE_EXTENSIONS.contains(&name))))
                    {
                        return Err("unsupported: used scene extension".into());
                    }
                } else if k == "extensionsRequired" {
                    if !path.is_empty() {
                        return Err("unsupported: extension declaration location".into());
                    }
                    if v.as_array()
                        .is_none_or(|a| a.iter().any(|s| s != "KHR_texture_transform"))
                    {
                        return Err("unsupported: required scene extension".into());
                    }
                } else {
                    extensions_scene(v, &format!("{path}/{k}"))?;
                }
            }
        }
        Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                extensions_scene(v, &format!("{path}/{i}"))?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn scratch(j: &Value, bytes: &[u8], end: usize, scene_asset: bool) -> Result<Vec<u8>, String> {
    let mut j = j.clone();
    strip_extensions(&mut j);
    let o = j.as_object_mut().ok_or("invalid: GLB JSON object")?;
    o.remove("animations");
    o.remove("images");
    o.remove("textures");
    o.remove("samplers");
    if let Some(meshes) = o.get_mut("meshes").and_then(Value::as_array_mut) {
        for mesh in meshes {
            if let Some(ps) = mesh.get_mut("primitives").and_then(Value::as_array_mut) {
                for p in ps {
                    if let Some(attrs) = p.get_mut("attributes").and_then(Value::as_object_mut) {
                        attrs.remove("TANGENT");
                        if scene_asset {
                            attrs.remove("COLOR_0");
                        }
                    }
                }
            }
        }
    }
    if let Some(ms) = o.get_mut("materials").and_then(Value::as_array_mut) {
        for m in ms {
            if let Some(pbr) = m
                .get_mut("pbrMetallicRoughness")
                .and_then(Value::as_object_mut)
            {
                pbr.remove("baseColorTexture");
                if scene_asset {
                    pbr.remove("metallicRoughnessTexture");
                    if let Some(bcf) = pbr.get_mut("baseColorFactor").and_then(Value::as_array_mut) {
                        if bcf.len() == 4 {
                            bcf[3] = Value::from(1.0);
                        }
                    }
                }
            }
            if let Some(m) = m.as_object_mut() {
                m.insert("doubleSided".into(), Value::Bool(false));
                if scene_asset {
                    m.remove("normalTexture");
                    m.remove("occlusionTexture");
                    m.remove("emissiveTexture");
                    m.remove("emissiveFactor");
                    m.remove("alphaMode");
                    m.remove("alphaCutoff");
                }
            }
        }
    }
    let mut b = serde_json::to_vec(&j).map_err(|e| e.to_string())?;
    while b.len() % 4 != 0 {
        b.push(b' ');
    }
    let total = 20 + b.len() + bytes.len() - end;
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&bytes[..8]);
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(b.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend(b);
    out.extend_from_slice(&bytes[end..]);
    Ok(out)
}
#[derive(Clone)]
pub(super) struct Material {
    pub(super) image: Option<usize>,
    pub(super) normal_image: Option<usize>,
    pub(super) normal_scale: f32,
    pub(super) mr_image: Option<usize>,
    pub(super) occlusion_in_mr: bool,
    pub(super) emissive_image: Option<usize>,
    pub(super) emissive_factor: [f32; 3],
    pub(super) alpha_mode: agp::assets::textured::AlphaModeDef,
    pub(super) sampling: Sampling,
    pub(super) double: bool,
    offset: [f32; 2],
    scale: [f32; 2],
    rotation: f32,
}
fn pair(v: Option<&Value>, default: [f32; 2]) -> Result<[f32; 2], String> {
    let Some(v) = v else {
        return Ok(default);
    };
    let a = v
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or("invalid: UV transform pair")?;
    let f = |v: &Value| {
        v.as_f64()
            .map(|n| n as f32)
            .filter(|n| n.is_finite())
            .ok_or("invalid: finite UV transform")
    };
    Ok([f(&a[0])?, f(&a[1])?])
}
fn transformed_uv(m: &Material, u: [f32; 2]) -> Result<[f32; 2], String> {
    let (s, c) = m.rotation.sin_cos();
    let x = u[0] * m.scale[0];
    let y = u[1] * m.scale[1];
    let out = [m.offset[0] + c * x - s * y, m.offset[1] + s * x + c * y];
    if out.iter().any(|v| !v.is_finite()) {
        return Err("invalid: transformed UV".into());
    }
    Ok(out)
}
fn sampling(v: &Value) -> Result<Sampling, String> {
    let enumv = |k: &str, d: u32| -> Result<u32, String> {
        v.get(k).map_or(Ok(d), |n| {
            uint(n, k).and_then(|n| u32::try_from(n).map_err(|_| "invalid: sampler enum".into()))
        })
    };
    let mut s = Sampling {
        mag: enumv("magFilter", 9729)?,
        min: enumv("minFilter", 9729)?,
        wrap_s: enumv("wrapS", 10497)?,
        wrap_t: enumv("wrapT", 10497)?,
    };
    s.min = match s.min {
        9728 | 9984 | 9986 => 9728,
        9729 | 9985 | 9987 => 9729,
        _ => return Err("unsupported: minFilter".into()),
    };
    if ![9728, 9729].contains(&s.mag)
        || ![33071, 33648, 10497].contains(&s.wrap_s)
        || ![33071, 33648, 10497].contains(&s.wrap_t)
    {
        return Err("unsupported: sampler".into());
    }
    Ok(s)
}
pub(super) struct Plan {
    j: Value,
    scratch: Vec<u8>,
    pub(super) scene_asset: bool,
    pub(super) cpu: usize,
    pub(super) gpu: usize,
    pub(super) materials: Vec<Material>,
    animation_bytes: usize,
}
fn inspect(bytes: &[u8], animated: bool) -> Result<Plan, String> {
    inspect_profile(bytes, animated, false, false)
}

pub(super) fn inspect_scene_asset(bytes: &[u8], animated: bool) -> Result<Plan, String> {
    inspect_profile(bytes, animated, true, false)
}

pub(super) fn inspect_deformable_scene(bytes: &[u8]) -> Result<Plan, String> {
    inspect_profile(bytes, false, true, true)
}

impl Plan {
    pub(super) fn animation_bytes(&self) -> usize {
        self.animation_bytes
    }

    pub(super) fn animation(&self, bin: &[u8]) -> Result<agp::assets::node_animation::Animation, String> {
        let animation = agp::assets::node_animation::Animation::from_parts(&self.j, bin)?;
        if animation.cpu_bytes != self.animation_bytes {
            return Err("invalid: animation preflight accounting drift".into());
        }
        Ok(animation)
    }

    pub(super) fn deformation(
        &self,
        document: &gltf::Document,
        bin: &[u8],
    ) -> Result<super::scene_assets::SceneDeformation, String> {
        let geometry = agp::assets::glb::DeformAsset::decode(document, bin)
            .map_err(|error| error.to_string())?;
        let animation = agp::assets::node_animation::deformation::DeformAnimation::from_parts(&self.j, bin, &geometry)?;
        Ok(super::scene_assets::SceneDeformation { geometry, animation })
    }
}

fn inspect_profile(bytes: &[u8], animated: bool, scene_asset: bool, deformable: bool) -> Result<Plan, String> {
    let (mut j, end) = if scene_asset {
        bounded_json(bytes, assets::MAX_SCENE_RAW + assets::MAX_JSON + 28)?
    } else {
        json(bytes)?
    };
    if scene_asset {
        extensions_scene(&j, "")?;
    } else {
        extensions(&j, "")?;
    }
    if animated || scene_asset {
        // glTF optional arrays are empty by definition. The animated profile
        // also admits untextured TRS fixtures; original identity bytes stay raw.
        let object = j.as_object_mut().ok_or("invalid: GLB JSON object")?;
        for name in ["images", "textures", "samplers", "materials"] {
            object
                .entry(name)
                .or_insert_with(|| Value::Array(Vec::new()));
        }
    }
    if !animated && !deformable
        && j.get("animations")
            .is_some_and(|v| v.as_array().is_none_or(|a| !a.is_empty()))
    {
        return Err("unsupported: animations require explicit node animation profile".into());
    }
    let animation_bytes = if animated {
        agp::assets::node_animation::Animation::preflight(&j, &bytes[end + 8..])?
    } else {
        0
    };
    // Validate original references before scratch removes image declarations.
    // Every material is admitted, including those unused by scene primitives.
    let g = gltf::Gltf::from_slice(bytes).map_err(|e| format!("invalid: glTF {e}"))?;
    if !scene_asset {
        for material in g.materials() {
            let pbr = material.pbr_metallic_roughness();
            for (channel, present) in [
                ("normalTexture", material.normal_texture().is_some()),
                ("occlusionTexture", material.occlusion_texture().is_some()),
                ("emissiveTexture", material.emissive_texture().is_some()),
                (
                    "metallicRoughnessTexture",
                    pbr.metallic_roughness_texture().is_some(),
                ),
            ] {
                if present {
                    return Err(format!("unsupported: material {channel}"));
                }
            }
        }
    }
    let clean = scratch(&j, bytes, end, scene_asset)?;
    let (_, cpu, gpu, _) = if deformable {
        assets::preflight_deformable(&clean)?
    } else {
        assets::preflight_static(&clean, scene_asset)?
    };
    // Fixed Kenney meshes carry unused tangents. Check their semantic type
    // before typed reading, after the common all-accessor span validation.
    let bin = g.blob.as_deref().ok_or("invalid: BIN")?;
    if !scene_asset {
        for mesh in g.meshes() {
            for p in mesh.primitives() {
                if let Some(t) = p.get(&gltf::Semantic::Tangents) {
                    if t.data_type() != gltf::accessor::DataType::F32
                        || t.dimensions() != gltf::accessor::Dimensions::Vec4
                        || t.normalized()
                        || t.count()
                            != p.get(&gltf::Semantic::Positions)
                                .ok_or("invalid: POSITION")?
                                .count()
                    {
                        return Err("invalid: tangent accessor type/count".into());
                    }
                    for t in p
                        .reader(|_| Some(bin))
                        .read_tangents()
                        .ok_or("invalid: tangent storage")?
                    {
                        if t.iter().any(|v| !v.is_finite()) || (t[3] != 1. && t[3] != -1.) {
                            return Err("invalid: finite tangent/w".into());
                        }
                    }
                }
            }
        }
    }
    let images = array(&j, "images")?;
    let max_images = if scene_asset { 32 } else { 8 };
    if (images.is_empty() && !animated && !scene_asset) || images.len() > max_images {
        return Err("resource limit: declared images".into());
    }
    let mime_ok = |v: &Value| {
        v == "image/png" || (scene_asset && v == "image/jpeg")
    };
    let mut image_sources = BTreeSet::new();
    for i in images {
        match (i.get("uri"), i.get("bufferView")) {
            (Some(u), None) => {
                let raw_uri = u.as_str().ok_or("invalid: image URI")?;
                if scene_asset {
                    uri_scene(raw_uri)?;
                } else {
                    uri(raw_uri)?;
                }
                if !image_sources.insert(format!("uri:{raw_uri}")) {
                    return Err("invalid: duplicate image source edge".into());
                }
                if i.get("mimeType").is_some_and(|v| !mime_ok(v)) {
                    return Err("unsupported: image mime".into());
                }
            }
            (None, Some(v)) => {
                let index = uint(v, "image bufferView")?;
                if !image_sources.insert(format!("view:{index}")) {
                    return Err("invalid: duplicate image source edge".into());
                }
                let view = g
                    .views()
                    .nth(index)
                    .ok_or("invalid: image bufferView index")?;
                if view.stride().is_some() || view.buffer().index() != 0 {
                    return Err("invalid: image bufferView layout".into());
                }
                if !mime_ok(&i["mimeType"]) {
                    return Err("unsupported: embedded image mime".into());
                }
            }
            _ => return Err("invalid: exactly one image source".into()),
        }
    }
    let samplers = j
        .get("samplers")
        .map(|_| array(&j, "samplers"))
        .transpose()?
        .cloned()
        .unwrap_or_default();
    let samplers = samplers
        .iter()
        .map(sampling)
        .collect::<Result<Vec<_>, _>>()?;
    let mut textures = vec![];
    for t in array(&j, "textures")? {
        let source = uint(&t["source"], "texture source")?;
        if source >= images.len() {
            return Err("invalid: texture image index".into());
        }
        let s = if let Some(s) = t.get("sampler") {
            *samplers
                .get(uint(s, "sampler index")?)
                .ok_or("invalid: sampler index")?
        } else {
            Sampling::default()
        };
        textures.push((source, s));
    }
    let mut materials = vec![];
    for m in j
        .get("materials")
        .map(|_| array(&j, "materials"))
        .transpose()?
        .into_iter()
        .flatten()
    {
        let mut material = Material {
            image: None,
            normal_image: None,
            normal_scale: 1.0,
            mr_image: None,
            occlusion_in_mr: false,
            emissive_image: None,
            emissive_factor: [0.0; 3],
            alpha_mode: agp::assets::textured::AlphaModeDef::Opaque,
            sampling: Sampling::default(),
            double: false,
            offset: [0.; 2],
            scale: [1.; 2],
            rotation: 0.,
        };
        if let Some(d) = m.get("doubleSided") {
            material.double = d.as_bool().ok_or("invalid: doubleSided")?;
        }
        if scene_asset {
            if let Some(am) = m.get("alphaMode").and_then(Value::as_str) {
                material.alpha_mode = match am {
                    "OPAQUE" => agp::assets::textured::AlphaModeDef::Opaque,
                    "MASK" => {
                        let cutoff = m
                            .get("alphaCutoff")
                            .and_then(Value::as_f64)
                            .map_or(0.5, |v| (v as f32).clamp(0.0, 1.0));
                        agp::assets::textured::AlphaModeDef::Mask(cutoff)
                    }
                    "BLEND" => agp::assets::textured::AlphaModeDef::Blend,
                    other => return Err(format!("unsupported: alphaMode {other}")),
                };
            }
            if let Some(ef) = m.get("emissiveFactor").and_then(Value::as_array) {
                if ef.len() != 3 {
                    return Err("invalid: emissiveFactor length".into());
                }
                for (slot, val) in material.emissive_factor.iter_mut().zip(ef) {
                    let f = val.as_f64().ok_or("invalid: emissiveFactor number")? as f32;
                    if !f.is_finite() || f < 0.0 {
                        return Err("invalid: non-finite or negative emissiveFactor".into());
                    }
                    *slot = f;
                }
            }
            if let Some(nt) = m.get("normalTexture") {
                if nt.get("texCoord").is_some_and(|v| v != 0) {
                    return Err("unsupported: normalTexture UV0 only".into());
                }
                let (image, s) = textures
                    .get(uint(&nt["index"], "normal texture index")?)
                    .ok_or("invalid: normal texture index")?;
                material.normal_image = Some(*image);
                if material.image.is_none() {
                    material.sampling = *s;
                }
                if let Some(sc) = nt.get("scale").and_then(Value::as_f64) {
                    let f = sc as f32;
                    if f.is_finite() && (0.0..=4.0).contains(&f) {
                        material.normal_scale = f;
                    }
                }
            }
            if let Some(mrt) = m
                .get("pbrMetallicRoughness")
                .and_then(|p| p.get("metallicRoughnessTexture"))
            {
                if mrt.get("texCoord").is_some_and(|v| v != 0) {
                    return Err("unsupported: metallicRoughnessTexture UV0 only".into());
                }
                let (image, _) = textures
                    .get(uint(&mrt["index"], "metallicRoughness texture index")?)
                    .ok_or("invalid: metallicRoughness texture index")?;
                material.mr_image = Some(*image);
            }
            if let Some(ot) = m.get("occlusionTexture") {
                if ot.get("texCoord").is_some_and(|v| v != 0) {
                    return Err("unsupported: occlusionTexture UV0 only".into());
                }
                let (image, _) = textures
                    .get(uint(&ot["index"], "occlusion texture index")?)
                    .ok_or("invalid: occlusion texture index")?;
                if material.mr_image == Some(*image) {
                    material.occlusion_in_mr = true;
                }
            }
            if let Some(et) = m.get("emissiveTexture") {
                if et.get("texCoord").is_some_and(|v| v != 0) {
                    return Err("unsupported: emissiveTexture UV0 only".into());
                }
                let (image, _) = textures
                    .get(uint(&et["index"], "emissive texture index")?)
                    .ok_or("invalid: emissive texture index")?;
                material.emissive_image = Some(*image);
            }
        }
        if let Some(t) = m
            .get("pbrMetallicRoughness")
            .and_then(|p| p.get("baseColorTexture"))
        {
            if t.get("texCoord").is_some_and(|v| v != 0) {
                return Err("unsupported: UV0 only".into());
            }
            let (image, s) = textures
                .get(uint(&t["index"], "texture index")?)
                .ok_or("invalid: texture index")?;
            material.image = Some(*image);
            material.sampling = *s;
            if let Some(x) = t
                .get("extensions")
                .and_then(|e| e.get("KHR_texture_transform"))
            {
                let obj = x.as_object().ok_or("invalid: texture transform")?;
                if obj
                    .keys()
                    .any(|k| !["offset", "scale", "rotation", "texCoord"].contains(&k.as_str()))
                {
                    return Err("unsupported: texture transform member".into());
                }
                if x.get("texCoord").is_some_and(|v| v != 0) {
                    return Err("unsupported: transform UV0 only".into());
                }
                material.offset = pair(x.get("offset"), [0.; 2])?;
                material.scale = pair(x.get("scale"), [1.; 2])?;
                material.rotation = x.get("rotation").map_or(Ok(0.), |v| {
                    v.as_f64()
                        .map(|n| n as f32)
                        .filter(|n| n.is_finite())
                        .ok_or("invalid: UV rotation")
                })?;
            }
        }
        materials.push(material);
    }
    // This includes unused primitives: neither missing UV nor an overflowing
    // effective transform may reach PNG IO/decoding or GPU preparation.
    for mesh in g.meshes() {
        for p in mesh.primitives() {
            if let Some(m) = p.material().index().and_then(|i| materials.get(i)) {
                let any_tex = m.image.is_some()
                    || m.normal_image.is_some()
                    || m.mr_image.is_some()
                    || m.emissive_image.is_some();
                if any_tex {
                    let uv = p
                        .reader(|_| Some(bin))
                        .read_tex_coords(0)
                        .ok_or("invalid: textured primitive requires UV0")?;
                    for u in uv.into_f32() {
                        transformed_uv(m, u)?;
                    }
                }
            }
        }
    }
    Ok(Plan {
        animation_bytes,
        j,
        scratch: clean,
        scene_asset,
        cpu,
        gpu,
        materials,
    })
}
pub(super) type RawImages = (Vec<ImageRef>, Vec<Arc<[u8]>>, BTreeMap<String, Arc<[u8]>>);
pub(super) fn image_inputs(
    plan: &Plan,
    bytes: &[u8],
    hd: bool,
    mut external: impl FnMut(&str) -> Result<Arc<[u8]>, String>,
) -> Result<RawImages, String> {
    let g = gltf::Gltf::from_slice(bytes).map_err(|e| format!("invalid: glTF {e}"))?;
    let bin = g.blob.as_deref().ok_or("invalid: BIN")?;
    let mut refs = vec![];
    let mut raws = vec![];
    let mut dependencies = BTreeMap::new();
    let mut sources = BTreeSet::new();
    for i in array(&plan.j, "images")? {
        let (source, b): (String, Arc<[u8]>) = if let Some(u) = i.get("uri") {
            let u = u.as_str().ok_or("invalid: image URI")?;
            if plan.scene_asset {
                uri_scene(u)?;
            } else {
                uri(u)?;
            }
            (format!("uri:{u}"), external(u)?)
        } else {
            let index = uint(&i["bufferView"], "image view")?;
            let view = g
                .views()
                .nth(index)
                .ok_or("invalid: image bufferView index")?;
            let end = view
                .offset()
                .checked_add(view.length())
                .ok_or("invalid: image span")?;
            if view.buffer().index() != 0 || view.stride().is_some() {
                return Err("invalid: image bufferView layout".into());
            }
            (
                format!("view:{index}"),
                bin.get(view.offset()..end)
                    .ok_or("invalid: image bufferView span")?
                    .into(),
            )
        };
        if !sources.insert(source.clone()) {
            return Err("invalid: duplicate image source edge".into());
        }
        let max_img_raw = if plan.scene_asset {
            assets::MAX_SCENE_RAW
        } else {
            assets::MAX_RAW
        };
        if b.len() > max_img_raw {
            return Err("resource limit: image raw".into());
        }
        let h = if plan.scene_asset {
            agp::assets::png::preflight_scene_image(&b, hd)?
        } else {
            agp::assets::preflight_png(&b)?
        };
        let id = sha(&b);
        if source.starts_with("uri:") {
            dependencies.insert(id.clone(), b.clone());
        }
        refs.push(ImageRef {
            source,
            sha256: id,
            byte_length: b.len(),
            width: h.width,
            height: h.height,
        });
        raws.push(b);
    }
    Ok((refs, raws, dependencies))
}
struct Usage {
    raw: BTreeMap<String, usize>,
    images: BTreeMap<String, usize>,
    geometry: BTreeMap<String, (usize, usize)>,
    model_images: BTreeSet<String>,
    sprite_images: BTreeSet<String>,
    manager_required: bool,
    audio_asset_reserves_service: bool,
}
impl Usage {
    fn from_registry(r: &Registry) -> Self {
        let mut u = Self {
            raw: BTreeMap::new(),
            images: BTreeMap::new(),
            geometry: BTreeMap::new(),
            model_images: BTreeSet::new(),
            sprite_images: BTreeSet::new(),
            manager_required: r.audio_manager_required,
            audio_asset_reserves_service: false,
        };
        for a in r.values() {
            u.add(a);
        }
        u
    }
    fn uncovered_service_cpu(&self) -> usize {
        if self.manager_required && !self.audio_asset_reserves_service {
            super::public_audio::native::Native::reserved_bytes()
        } else {
            0
        }
    }
    fn add(&mut self, a: &Asset) {
        self.audio_asset_reserves_service |= a.audio.is_some();
        self.raw.insert(a.identity.sha256.clone(), a.bytes.len());
        for (k, b) in &a.dependencies {
            self.raw.insert(k.clone(), b.len());
        }
        if let Some(i) = &a.image {
            self.images.insert(i.source_sha256.clone(), i.rgba.len());
            self.sprite_images.insert(i.source_sha256.clone());
        } else {
            self.geometry
                .insert(a.identity.key(), (a.cpu_bytes, a.gpu_bytes));
        }
        for i in &a.model_images {
            self.images.insert(i.source_sha256.clone(), i.rgba.len());
            self.model_images.insert(i.source_sha256.clone());
        }
    }
    fn cross_surface_pixels(&self) -> usize {
        // These two surfaces own separate staged GPU stores, although their
        // CPU PNG payload is shared. Reserve both physical textures.
        self.model_images
            .intersection(&self.sprite_images)
            .map(|id| self.images[id])
            .sum()
    }
    fn check(&self) -> Result<(), String> {
        let pixels = self.images.values().sum::<usize>();
        let cpu = self.geometry.values().map(|n| n.0).sum::<usize>()
            + pixels
            + self.uncovered_service_cpu();
        let gpu = self.geometry.values().map(|n| n.1).sum::<usize>()
            + pixels
            + self.cross_surface_pixels();
        if self.raw.len() > 8
            || self.raw.values().sum::<usize>() > assets::MAX_RAW_TOTAL
            || cpu > assets::MAX_GEOMETRY
            || gpu > assets::MAX_GEOMETRY
        {
            return Err("resource limit: active asset union (including textures)".into());
        }
        Ok(())
    }
}
pub fn check_union(r: &Registry) -> Result<(), String> {
    let u = Usage::from_registry(r);
    u.check()
}

/// The legacy model and sprite decoders use the same union, so importing a
/// sprite cannot evade pixels already owned through a model closure.
pub(super) fn candidate_budget(
    r: &Registry,
    id: &str,
    len: usize,
    cpu: usize,
    gpu: usize,
    image: bool,
) -> Result<(), String> {
    let mut u = Usage::from_registry(r);
    u.raw.insert(id.into(), len);
    if image {
        u.images.insert(id.into(), cpu);
        u.sprite_images.insert(id.into());
    } else {
        u.geometry.insert(format!("sha256:{id}"), (cpu, gpu));
    }
    u.check()
        .map_err(|_| "resource limit: candidate/resident union before decode".into())
}

/// Audio assets already include the conservative service reservation. A first
/// audio candidate replaces, rather than duplicates, a Host-only reservation.
pub(super) fn candidate_audio_budget(
    r: &Registry,
    id: &str,
    len: usize,
    cpu: usize,
) -> Result<(), String> {
    let mut u = Usage::from_registry(r);
    u.audio_asset_reserves_service = true;
    u.raw.insert(id.into(), len);
    u.geometry.insert(format!("sha256:{id}"), (cpu, 0));
    u.check()
        .map_err(|_| "audio_resource_limit: candidate/resident service union before decode".into())
}
pub fn uncovered_audio_service_cpu(r: &Registry) -> usize {
    Usage::from_registry(r).uncovered_service_cpu()
}

/// Inspectable totals use exactly the same identity deduplication as admission.
pub fn usage(r: &Registry) -> (usize, usize, usize, usize) {
    let u = Usage::from_registry(r);
    let pixels = u.images.values().sum::<usize>();
    (
        u.raw.len(),
        u.raw.values().sum(),
        u.geometry.values().map(|n| n.0).sum::<usize>() + pixels + u.uncovered_service_cpu(),
        u.geometry.values().map(|n| n.1).sum::<usize>() + pixels + u.cross_surface_pixels(),
    )
}

pub struct Blob {
    pub identity: AssetRef,
    pub bytes: Arc<[u8]>,
}
pub fn blobs(r: &Registry) -> Result<BTreeMap<String, Blob>, String> {
    let mut out = BTreeMap::new();
    for a in r.values() {
        let mut identity = a.identity.clone();
        identity.closure = None;
        out.insert(
            format!("{}.{}", identity.sha256, identity.format),
            Blob {
                identity,
                bytes: a.bytes.clone(),
            },
        );
        for (id, b) in &a.dependencies {
            let h = agp::assets::preflight_png(b)?;
            let identity = AssetRef {
                audio: None,
                closure: None,
                format: "png".into(),
                sha256: id.clone(),
                byte_length: b.len(),
                name: None,
                width: Some(h.width),
                height: Some(h.height),
            };
            out.insert(
                format!("{id}.png"),
                Blob {
                    identity,
                    bytes: b.clone(),
                },
            );
        }
    }
    Ok(out)
}

fn decode(
    bytes: Arc<[u8]>,
    name: Option<String>,
    existing: &Registry,
    external: impl FnMut(&str) -> Result<Arc<[u8]>, String>,
    animated: bool,
) -> Result<Arc<Asset>, String> {
    let start = std::time::Instant::now();
    let plan = inspect(&bytes, animated)?;
    let (refs, raws, dependencies) = image_inputs(&plan, &bytes, false, external)?;
    let root_sha = sha(&bytes);
    let id = closure_id(&root_sha, bytes.len(), &refs, animated);
    if let Some(old) = existing.get(&format!("closure:{id}")) {
        return Ok(old.clone());
    }
    let g = gltf::Gltf::from_slice(&bytes).map_err(|e| format!("invalid: glTF {e}"))?;
    let extra = g
        .nodes()
        .filter_map(|n| n.mesh())
        .map(|m| {
            m.primitives()
                .map(|p| {
                    p.get(&gltf::Semantic::Positions).unwrap().count() * 8
                        + std::mem::size_of::<MeshVisual>()
                })
                .sum::<usize>()
        })
        .sum::<usize>();
    // Conservative retained metadata charge includes edge strings, Arc/map
    // entries and the per-primitive sampler/node associations (not scratch).
    let metadata = refs
        .iter()
        .map(|i| 1024 + i.source.len() + i.sha256.len())
        .sum::<usize>();
    let cpu = plan.cpu + extra + metadata + plan.animation_bytes;
    let gpu = plan.gpu
        + g.nodes()
            .filter_map(|n| n.mesh())
            .map(|m| {
                m.primitives()
                    .map(|p| p.get(&gltf::Semantic::Positions).unwrap().count() * 8)
                    .sum::<usize>()
            })
            .sum::<usize>();
    let mut usage = Usage::from_registry(existing);
    usage.raw.insert(root_sha.clone(), bytes.len());
    for (k, b) in &dependencies {
        usage.raw.insert(k.clone(), b.len());
    }
    for i in &refs {
        usage
            .images
            .insert(i.sha256.clone(), i.width as usize * i.height as usize * 4);
        usage.model_images.insert(i.sha256.clone());
    }
    usage.geometry.insert(format!("closure:{id}"), (cpu, gpu));
    usage.check()?;
    // No key/output payload or decoded image/geometry exists before the full
    // closure + resident union gate. The immutable raw bytes cannot change.
    let animation = if animated {
        Some(Arc::new(plan.animation(g.blob.as_deref().ok_or("invalid: BIN")?)?))
    } else {
        None
    };
    let mut images: Vec<Arc<ImageData>> = vec![];
    let mut decoded: BTreeMap<String, Arc<ImageData>> = BTreeMap::new();
    for a in existing.values() {
        if let Some(i) = &a.image {
            decoded.insert(i.source_sha256.clone(), i.clone());
        }
        for i in &a.model_images {
            decoded.insert(i.source_sha256.clone(), i.clone());
        }
    }
    for (r, b) in refs.iter().zip(&raws) {
        let image = if let Some(i) = decoded.get(&r.sha256) {
            i.clone()
        } else {
            assets::record_decode();
            let image = Arc::new(agp::assets::decode_png_bytes(b, &r.sha256)?);
            if image.rgba.chunks_exact(4).any(|p| p[3] != 255) {
                return Err("unsupported: opaque model PNG required".into());
            }
            decoded.insert(r.sha256.clone(), image.clone());
            image
        };
        if image.rgba.chunks_exact(4).any(|p| p[3] != 255) {
            return Err("unsupported: opaque model PNG required".into());
        }
        images.push(image);
    }
    let decoded = assets::decode(plan.scratch.clone(), None)?;
    let mut model = Arc::try_unwrap(decoded)
        .map_err(|_| "invalid: private decoder owner")?
        .model;
    let bin = g.blob.as_deref().ok_or("invalid: BIN")?;
    fn visit(
        node: gltf::Node<'_>,
        parent: Mat4,
        bin: &[u8],
        plan: &Plan,
        images: &[Arc<ImageData>],
        visuals: &mut Vec<MeshVisual>,
    ) -> Result<(), String> {
        let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        if let Some(mesh) = node.mesh() {
            for (pi, p) in mesh.primitives().enumerate() {
                let material = p.material().index().and_then(|i| plan.materials.get(i));
                let count = p
                    .get(&gltf::Semantic::Positions)
                    .ok_or("invalid: POSITION")?
                    .count();
                let mut uv = p
                    .reader(|_| Some(bin))
                    .read_tex_coords(0)
                    .map(|a| a.into_f32().collect::<Vec<_>>())
                    .unwrap_or_else(|| vec![[0.; 2]; count]);
                if let Some(m) = material {
                    if m.image.is_some() && p.get(&gltf::Semantic::TexCoords(0)).is_none() {
                        return Err("invalid: textured primitive requires UV0".into());
                    }
                    for u in &mut uv {
                        *u = transformed_uv(m, *u)?;
                    }
                }
                visuals.push(MeshVisual {
                    uv,
                    vertex_colors: None,
                    image: material.and_then(|m| m.image.map(|i| images[i].clone())),
                    normal_image: material.and_then(|m| m.normal_image.map(|i| images[i].clone())),
                    normal_scale: material.map_or(1.0, |m| m.normal_scale),
                    metallic_roughness_image: material.and_then(|m| m.mr_image.map(|i| images[i].clone())),
                    occlusion_in_mr: material.is_some_and(|m| m.occlusion_in_mr),
                    emissive_image: material.and_then(|m| m.emissive_image.map(|i| images[i].clone())),
                    emissive_factor: material.map_or([0.0; 3], |m| m.emissive_factor),
                    alpha_mode: material.map_or(Default::default(), |m| m.alpha_mode),
                    sampling: material.map_or(Sampling::default(), |m| m.sampling),
                    double_sided: material.is_some_and(|m| m.double),
                    node_index: node.index(),
                    mesh_index: mesh.index(),
                    primitive_index: pi,
                    world: world.to_cols_array_2d(),
                });
            }
        }
        for child in node.children() {
            visit(child, world, bin, plan, images, visuals)?;
        }
        Ok(())
    }
    let mut visuals = vec![];
    for n in g
        .default_scene()
        .unwrap_or_else(|| g.scenes().next().unwrap())
        .nodes()
    {
        visit(n, Mat4::IDENTITY, bin, &plan, &images, &mut visuals)?;
    }
    if visuals.len() != model.meshes.len() {
        return Err("invalid: source primitive association".into());
    }
    for (m, v) in model.meshes.iter_mut().zip(visuals) {
        m.visual = Some(v);
    }
    model.source_sha256 = id.clone();
    let identity = AssetRef {
        audio: None,
        closure: Some(Closure {
            id,
            images: refs,
            node_animation: animated,
        }),
        format: "glb".into(),
        sha256: root_sha,
        byte_length: bytes.len(),
        name,
        width: None,
        height: None,
    };
    identity.validate()?;
    let a = Arc::new(Asset {
        audio: None,
        animation,
        model_images: images,
        dependencies,
        identity,
        bytes: bytes.into(),
        model,
        image: None,
        cpu_bytes: cpu,
        gpu_bytes: gpu,
        decode_us: start.elapsed().as_micros(),
    });
    let mut r = existing.clone();
    assets::insert(&mut r, a.clone())?;
    Ok(a)
}
pub fn import(path: &Path, bytes: Arc<[u8]>, existing: &Registry) -> Result<Arc<Asset>, String> {
    assets::regular_path(path, false)?;
    let root = path.parent().ok_or("invalid: model root")?;
    let mut pool = RawPool::new(existing);
    pool.known.insert(sha(&bytes), bytes.clone());
    decode(
        bytes,
        path.file_name()
            .map(|s| s.to_string_lossy().chars().take(128).collect()),
        existing,
        |u| pool.read(&root.join(u)),
        false,
    )
}
pub fn import_animated(
    path: &Path,
    bytes: Arc<[u8]>,
    existing: &Registry,
) -> Result<Arc<Asset>, String> {
    assets::regular_path(path, false)?;
    let root = path.parent().ok_or("invalid: model root")?;
    let mut pool = RawPool::new(existing);
    pool.known.insert(sha(&bytes), bytes.clone());
    decode(
        bytes,
        path.file_name()
            .map(|s| s.to_string_lossy().chars().take(128).collect()),
        existing,
        |u| pool.read(&root.join(u)),
        true,
    )
}
pub fn load_declared(path: &Path, a: &AssetRef, existing: &Registry) -> Result<Arc<Asset>, String> {
    a.validate()?;
    let mut pool = RawPool::new(existing);
    let bytes = pool.read(path)?;
    if bytes.len() != a.byte_length || sha(&bytes) != a.sha256 {
        return Err("conflict: model root identity".into());
    }
    let closure = a.closure.as_ref().ok_or("invalid: model closure missing")?;
    let root = path.parent().ok_or("invalid: assets root")?;
    let loaded = decode(
        bytes,
        a.name.clone(),
        existing,
        |u| {
            let edge = format!("uri:{u}");
            let image = closure
                .images
                .iter()
                .find(|i| i.source == edge)
                .ok_or("conflict: model dependency edge")?;
            let b = pool.read(&root.join(format!("{}.png", image.sha256)))?;
            if b.len() != image.byte_length || sha(&b) != image.sha256 {
                return Err("conflict: model dependency identity".into());
            }
            Ok(b)
        },
        closure.node_animation,
    )?;
    if !loaded.identity.same_content(a) {
        return Err("conflict: model closure binding".into());
    }
    Ok(loaded)
}
