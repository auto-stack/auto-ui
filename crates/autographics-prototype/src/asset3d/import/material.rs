use super::files::{number, Files};
use crate::{
    assets::{
        png::{decode_scene_image, preflight_scene_image},
        textured::{AlphaModeDef, MeshVisual, Sampling},
        MeshData,
    },
    render3d::{MaterialImage, MaterialMaps},
};
use glam::Mat4;
use gltf::{image::Source, material::AlphaMode, Document, Semantic};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Images {
    raw: Vec<MaterialImage>,
    combined: BTreeMap<(Option<String>, String, u32), MaterialImage>,
    decoded: usize,
}

impl Images {
    fn charge(&mut self, w: u32, h: u32) -> Result<(), String> {
        self.decoded += w as usize * h as usize * 4;
        if self.decoded > 256 << 20 {
            return Err("decoded model maps exceed 256 MiB".into());
        }
        Ok(())
    }

    pub fn read(doc: &Document, bin: &[u8], files: &mut Files) -> Result<Self, String> {
        let mut images = Self::default();
        let mut by_sha = BTreeMap::<String, MaterialImage>::new();
        for image in doc.images() {
            let external;
            let (data, mime) = match image.source() {
                Source::View { view, mime_type } => {
                    if view.stride().is_some() {
                        return Err("image view cannot be strided".into());
                    }
                    (
                        &bin[view.offset()..view.offset() + view.length()],
                        Some(mime_type),
                    )
                }
                Source::Uri { uri, mime_type } => {
                    external = files.external(uri, &["png", "jpg", "jpeg"])?;
                    (external.as_ref(), mime_type)
                }
            };
            if let Some(mime) = mime {
                let actual = if data.starts_with(b"\x89PNG") {
                    "image/png"
                } else {
                    "image/jpeg"
                };
                if mime != actual {
                    return Err(format!("image {} has mismatched MIME type", image.index()));
                }
            }
            let sha = format!("{:x}", Sha256::digest(data));
            if let Some(existing) = by_sha.get(&sha) {
                images.raw.push(existing.clone());
                continue;
            }
            let header = preflight_scene_image(data, true)?;
            images.charge(header.width, header.height)?;
            let decoded = decode_scene_image(data, &sha, true)?;
            let map = MaterialImage::admit(decoded.width, decoded.height, decoded.rgba, false)
                .map_err(|e| e.to_string())?;
            by_sha.insert(sha, map.clone());
            images.raw.push(map);
        }
        Ok(images)
    }

    // glTF allows an independent AO image. AGE reads AO from R of the
    // roughness/metallic map. Preserve G/B and apply the AO strength once.
    fn orm(
        &mut self,
        mr: Option<MaterialImage>,
        ao: Option<MaterialImage>,
        strength: f32,
    ) -> Result<Option<MaterialImage>, String> {
        let Some(ao) = ao else { return Ok(mr) };
        if strength == 1. && mr.as_ref().is_some_and(|map| map.sha256 == ao.sha256) {
            return Ok(mr);
        }
        let key = (
            mr.as_ref().map(|m| m.sha256.clone()),
            ao.sha256.clone(),
            strength.to_bits(),
        );
        if let Some(map) = self.combined.get(&key) {
            return Ok(Some(map.clone()));
        }
        let (w, h) = mr
            .as_ref()
            .map_or((ao.width, ao.height), |m| (m.width, m.height));
        self.charge(w, h)?;
        let mut pixels = mr.map_or_else(
            || vec![255; w as usize * h as usize * 4],
            |m| (*m.rgba).clone(),
        );
        for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
            let x = (i as u32 % w) * ao.width / w;
            let y = (i as u32 / w) * ao.height / h;
            let value = ao.rgba[((y * ao.width + x) * 4) as usize] as f32;
            pixel[0] = (255. + strength * (value - 255.)).round() as u8;
        }
        let result = MaterialImage::admit(w, h, pixels, false).map_err(|e| e.to_string())?;
        self.combined.insert(key, result.clone());
        Ok(Some(result))
    }
}

pub(super) fn mip_bytes(maps: &[MaterialMaps]) -> u64 {
    let mut used = BTreeSet::new();
    let mut bytes = 0u64;
    for m in maps {
        for image in [&m.albedo, &m.normal, &m.metallic, &m.roughness, &m.emissive]
            .into_iter()
            .flatten()
        {
            if !used.insert(&image.sha256) {
                continue;
            }
            let (mut w, mut h) = (image.width, image.height);
            loop {
                bytes += u64::from(w) * u64::from(h) * 4;
                if w == 1 && h == 1 {
                    break;
                }
                w = (w / 2).max(1);
                h = (h / 2).max(1);
            }
        }
    }
    bytes
}

#[derive(Clone, Copy, PartialEq)]
struct Uv {
    set: u32,
    scale: [f32; 2],
    offset: [f32; 2],
    rotation: f32,
}

fn float(value: Option<&Value>, default: f32) -> Result<f32, String> {
    value.map_or(Ok(default), |v| {
        v.as_f64()
            .map(|x| x as f32)
            .filter(|x| x.is_finite())
            .ok_or_else(|| "expected finite material value".into())
    })
}

impl Uv {
    fn read(info: &Value) -> Result<Self, String> {
        let transform = &info["extensions"]["KHR_texture_transform"];
        let pair = |field: &str, default: [f32; 2]| -> Result<_, String> {
            let Some(v) = transform.get(field) else {
                return Ok(default);
            };
            let p = v
                .as_array()
                .filter(|p| p.len() == 2)
                .ok_or("bad texture transform")?;
            Ok([float(p.first(), 0.)?, float(p.get(1), 0.)?])
        };
        let set = transform
            .get("texCoord")
            .or_else(|| info.get("texCoord"))
            .map_or(Ok(0), number)?;
        Ok(Self {
            set: u32::try_from(set).map_err(|_| "invalid UV index")?,
            scale: pair("scale", [1.; 2])?,
            offset: pair("offset", [0.; 2])?,
            rotation: float(transform.get("rotation"), 0.)?,
        })
    }
}

fn sampler(doc: &Value, texture: &Value) -> Result<Sampling, String> {
    let Some(index) = texture.get("sampler") else {
        return Ok(Sampling::default());
    };
    let value = &doc["samplers"][number(index)?];
    let field = |k: &str, default: u32| -> Result<u32, String> {
        value.get(k).map_or(Ok(default), |v| {
            u32::try_from(number(v)?).map_err(|_| "invalid sampling enum".into())
        })
    };
    let min = match field("minFilter", 9729)? {
        9728 | 9984 | 9986 => 9728,
        _ => 9729,
    };
    Ok(Sampling {
        min,
        mag: field("magFilter", 9729)?,
        wrap_s: field("wrapS", 10497)?,
        wrap_t: field("wrapT", 10497)?,
    })
}

pub(super) fn attach(
    mesh: &mut MeshData,
    mesh_index: usize,
    primitive: &gltf::Primitive<'_>,
    doc: &Value,
    bin: &[u8],
    images: &mut Images,
) -> Result<MaterialMaps, String> {
    let mat = primitive.material();
    let spec = mat.index().map_or(&Value::Null, |i| &doc["materials"][i]);
    if mat.name().is_none_or(str::is_empty) {
        mesh.material.name = mat
            .index()
            .map_or_else(|| "material_default".into(), |i| format!("material_{i}"));
    }
    let mut common = None;
    let mut sampling = Sampling::default();
    let mut map = |info: &Value, srgb: bool| -> Result<Option<MaterialImage>, String> {
        if info.is_null() {
            return Ok(None);
        }
        let uv = Uv::read(info)?;
        if common.is_some_and(|prev| prev != uv) {
            return Err("material maps require a common UV set and transform".into());
        }
        let texture = &doc["textures"][number(&info["index"])?];
        if common.is_none() {
            sampling = sampler(doc, texture)?;
        }
        common = Some(uv);
        let mut image = images
            .raw
            .get(number(&texture["source"])?)
            .ok_or("unknown glTF image")?
            .clone();
        if srgb {
            // The same decoded Arc can serve both color and linear-data bindings.
            image.srgb = true;
            image.sha256 = format!("{:x}", Sha256::digest(format!("sRGB/{}", image.sha256)));
        }
        Ok(Some(image))
    };
    let pbr = &spec["pbrMetallicRoughness"];
    let albedo = map(&pbr["baseColorTexture"], true)?;
    let normal = map(&spec["normalTexture"], false)?;
    let mr = map(&pbr["metallicRoughnessTexture"], false)?;
    let emissive = map(&spec["emissiveTexture"], true)?;
    let ao = map(&spec["occlusionTexture"], false)?;
    let has_ao = ao.is_some();
    let strength = mat.occlusion_texture().map_or(1., |a| a.strength());
    let normal_scale = mat.normal_texture().map_or(1., |a| a.scale());
    if !(0.0..=1.0).contains(&strength)
        || !(0.0..=4.0).contains(&normal_scale)
        || !mesh
            .material
            .base_color
            .into_iter()
            .chain([mesh.material.metallic, mesh.material.roughness])
            .all(|v| (0.0..=1.0).contains(&v))
    {
        return Err(format!("{} has invalid material factors", mesh.name));
    }
    let orm = images.orm(mr, ao, strength)?;
    let intensity = float(
        spec["extensions"]["KHR_materials_emissive_strength"].get("emissiveStrength"),
        1.,
    )?;
    let emissive_factor = mat.emissive_factor().map(|c| c * intensity);
    if !emissive_factor.iter().all(|v| v.is_finite() && *v >= 0.) {
        return Err("bad emissive factor".into());
    }
    let alpha_mode = match mat.alpha_mode() {
        AlphaMode::Opaque => AlphaModeDef::Opaque,
        AlphaMode::Blend => AlphaModeDef::Blend,
        AlphaMode::Mask => AlphaModeDef::Mask(mat.alpha_cutoff().unwrap_or(0.5)),
    };
    let reader = primitive.reader(|_| Some(bin));
    let n = mesh.positions.len();
    let set = common.map_or(0, |uv| uv.set);
    let mut uv: Vec<_> = match reader.read_tex_coords(set) {
        Some(coords) => coords.into_f32().collect(),
        None if common.is_some() => return Err(format!("{} lacks TEXCOORD_{set}", mesh.name)),
        None => vec![[0.; 2]; n],
    };
    if let Some(transform) = common {
        let (s, c) = transform.rotation.sin_cos();
        for pair in &mut uv {
            let x = pair[0] * transform.scale[0];
            let y = pair[1] * transform.scale[1];
            *pair = [
                c * x - s * y + transform.offset[0],
                s * x + c * y + transform.offset[1],
            ];
        }
    }
    let colors: Vec<_> = if primitive.get(&Semantic::Colors(0)).is_some() {
        reader
            .read_colors(0)
            .ok_or("unreadable COLOR_0")?
            .into_rgba_f32()
            .collect()
    } else {
        vec![[1.; 4]; n]
    };
    if uv.len() != n
        || colors.len() != n
        || uv
            .iter()
            .flatten()
            .chain(colors.iter().flatten())
            .any(|v| !v.is_finite())
    {
        return Err("invalid UV or vertex color values".into());
    }
    // MeshStore uses the material factor as a fallback for absent colors. Keep
    // it separate here so overriding a material does not tint COLOR_0 twice.
    mesh.visual = Some(MeshVisual {
        uv,
        vertex_colors: Some(colors),
        sampling,
        normal_scale,
        emissive_factor,
        alpha_mode,
        double_sided: mat.double_sided(),
        occlusion_in_mr: has_ao,
        image: None,
        normal_image: None,
        metallic_roughness_image: None,
        emissive_image: None,
        node_index: usize::MAX,
        mesh_index,
        primitive_index: primitive.index(),
        world: Mat4::IDENTITY.to_cols_array_2d(),
    });
    Ok(MaterialMaps {
        albedo,
        normal,
        roughness: orm.clone(),
        metallic: orm,
        emissive,
        ao_in_roughness_r: has_ao,
    })
}
