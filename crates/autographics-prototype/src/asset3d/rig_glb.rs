//! Attach an AGE template to a static mesh without rebuilding its vertex buffers,
//! UVs, materials or images. Input is a self-contained GLB with one identity mesh
//! node. Generated skeleton nodes are siblings of the skinned mesh in the scene.
use super::{
    binding::{BindingHints, SkinBinding, SkinMode},
    geometry::Geometry as MeshRecipe,
    human::{
        action::Action,
        expression::{self, Expressions},
        Profile,
    },
    rig::Rig,
    templates::BodyPlan,
};
use glam::{Mat4, Quat};
use gltf::{
    accessor::{DataType, Dimensions},
    Document, Glb, Semantic,
};
use serde_json::{json, Value};
use std::{collections::BTreeMap, ops::Range};

/// A static mesh with optional, explicit AGE hints in glTF mesh extras.
/// Other readers can ignore these and use the standard attributes directly.
pub fn figure_glb(plan: BodyPlan) -> Result<Vec<u8>, String> {
    static_glb(&MeshRecipe::Figure { plan })
}

/// Export a static human template with its optional skin atlas. Binding the
/// template using `BodyPlan::Human` adds joint and facial animation channels.
pub fn human_glb(profile: super::human::Profile) -> Result<Vec<u8>, String> {
    static_glb(&MeshRecipe::Avatar(profile))
}

/// Export one named figure from an Atom / JSON recipe, without its scene transforms.
pub fn recipe_figure_glb(path: &std::path::Path, name: &str) -> Result<Vec<u8>, String> {
    let recipe = super::recipe::Recipe::decode(&super::recipe::load(path)?)?;
    let mesh = recipe
        .meshes
        .get(name)
        .ok_or_else(|| format!("missing mesh '{name}'"))?;
    if !matches!(
        mesh,
        MeshRecipe::Figure { .. }
            | MeshRecipe::Technician { .. }
            | MeshRecipe::Human { .. }
            | MeshRecipe::Avatar(_)
    ) {
        return Err("expected figure, human or technician geometry".into());
    }
    static_glb(mesh)
}

fn static_glb(source: &MeshRecipe) -> Result<Vec<u8>, String> {
    let (model, hints) = source.generate()?;
    let mesh = model.meshes.first().ok_or("missing figure mesh")?;
    let visual = mesh.visual.as_ref().ok_or("missing figure UVs")?;
    let colors = visual
        .vertex_colors
        .as_ref()
        .ok_or("missing figure colors")?;
    let [min, max] = super::binding::bounds(&mesh.positions)?;
    let count = mesh.positions.len();
    if mesh.normals.len() != count || visual.uv.len() != count || colors.len() != count {
        return Err("figure attribute count mismatch".into());
    }
    let mut out = Output {
        doc: json!({
            "asset":{"version":"2.0","generator":"AGE 3D"},
            "scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0,"name":mesh.name}],
            "buffers":[{}],"bufferViews":[],"accessors":[],
            "materials":[{"name":mesh.material.name,"pbrMetallicRoughness":{
                "baseColorFactor":mesh.material.base_color,
                "roughnessFactor":mesh.material.roughness,"metallicFactor":mesh.material.metallic
            }}]
        }),
        bin: Vec::new(),
    };
    let p = out.floats(count, "VEC3", mesh.positions.iter().flatten().copied());
    out.doc["accessors"][p]["min"] = json!(min);
    out.doc["accessors"][p]["max"] = json!(max);
    let n = out.floats(count, "VEC3", mesh.normals.iter().flatten().copied());
    let uv = out.floats(count, "VEC2", visual.uv.iter().flatten().copied());
    let color = out.accessor(
        count,
        "VEC4",
        5121,
        colors.iter().flatten().map(|v| (v * 255.).round() as u8),
    );
    out.doc["accessors"][color]["normalized"] = json!(true);
    let indices = if count <= u16::MAX as usize {
        out.accessor(
            mesh.indices.len(),
            "SCALAR",
            5123,
            mesh.indices.iter().flat_map(|&i| (i as u16).to_le_bytes()),
        )
    } else {
        out.accessor(
            mesh.indices.len(),
            "SCALAR",
            5125,
            mesh.indices.iter().copied().flat_map(u32::to_le_bytes),
        )
    };
    out.doc["meshes"] = json!([{"name":mesh.name,"primitives":[{
        "attributes":{"POSITION":p,"NORMAL":n,"TEXCOORD_0":uv,"COLOR_0":color},
        "indices":indices,"material":0
    }]}]);
    if let Some(hints) = hints {
        out.doc["meshes"][0]["extras"] = json!({"age_binding_v1":hints});
    }
    if let Some(profile) = source.human_profile() {
        let profile = profile.resolve_identity()?;
        out.doc["meshes"][0]["extras"]["age_human_v1"] = json!(profile);
        if let Some(detail) = profile.surface() {
            out.skin_maps(detail.bake()?)?;
            let mat = &mut out.doc["materials"][0];
            if detail.look.is_some() {
                mat["extras"]["age_complexion_v1"] = json!(true);
            }
            if detail.hair.is_some() {
                mat["extras"]["age_groom_v1"] = json!(true);
                mat["doubleSided"] = json!(true);
                mat["alphaMode"] = json!("MASK");
                mat["alphaCutoff"] = json!(0.5);
            }
        }
    }
    out.finish()
}

pub fn bind_glb(
    bytes: &[u8],
    plan: BodyPlan,
    landmarks: &BTreeMap<String, [f32; 3]>,
) -> Result<Vec<u8>, String> {
    bind_glb_mode(bytes, plan, landmarks, SkinMode::Auto)
}
pub fn bind_glb_mode(
    bytes: &[u8],
    plan: BodyPlan,
    landmarks: &BTreeMap<String, [f32; 3]>,
    mode: SkinMode,
) -> Result<Vec<u8>, String> {
    bind_glb_inner(bytes, plan, landmarks, None, mode)
}

/// Replace embedded regions and landmarks with an explicit binding sidecar.
/// Vertex offsets follow the first occurrence of each distinct POSITION accessor.
pub fn bind_glb_with_hints(bytes: &[u8], hints: &BindingHints) -> Result<Vec<u8>, String> {
    bind_glb_with_hints_mode(bytes, hints, SkinMode::Auto)
}
pub fn bind_glb_with_hints_mode(
    bytes: &[u8],
    hints: &BindingHints,
    mode: SkinMode,
) -> Result<Vec<u8>, String> {
    bind_glb_inner(bytes, hints.plan, &BTreeMap::new(), Some(hints), mode)
}

fn bind_glb_inner(
    bytes: &[u8],
    plan: BodyPlan,
    landmarks: &BTreeMap<String, [f32; 3]>,
    replacement: Option<&BindingHints>,
    mode: SkinMode,
) -> Result<Vec<u8>, String> {
    if bytes.len() < 20
        || bytes.len() > u32::MAX as usize
        || bytes[8..12] != (bytes.len() as u32).to_le_bytes()
    {
        return Err("invalid GLB header length".into());
    }
    let glb = Glb::from_slice(bytes).map_err(|e| format!("invalid GLB: {e}"))?;
    let gltf::Gltf { document, blob } =
        gltf::Gltf::from_slice(bytes).map_err(|e| format!("invalid glTF: {e}"))?;
    let mut out = Output {
        doc: serde_json::from_slice(&glb.json).map_err(|e| format!("invalid GLB JSON: {e}"))?,
        bin: blob.ok_or("missing embedded BIN chunk")?,
    };
    if 28 + glb.json.len() + out.bin.len() != bytes.len() {
        return Err("expected exactly one JSON chunk and one BIN chunk".into());
    }
    check_source(&document, &out)?;
    let mesh = geometry(&document, &out.bin)?;
    if let Some(info) = replacement {
        let extras = &mut out.doc["meshes"][0]["extras"];
        if extras.is_null() {
            *extras = json!({});
        }
        let obj = extras
            .as_object_mut()
            .ok_or("mesh extras must be an object to store AGE binding hints")?;
        obj.insert(
            "age_binding_v1".into(),
            serde_json::to_value(info).map_err(|e| e.to_string())?,
        );
    }
    let mut expressions = None;
    let (rig, skin) = if let Some(info) = out.doc["meshes"][0]["extras"].get("age_binding_v1") {
        let hints: BindingHints =
            serde_json::from_value(info.clone()).map_err(|e| format!("age_binding_v1: {e}"))?;
        if hints.plan != plan {
            return Err("age_binding_v1 body plan mismatch".into());
        }
        let rig = hints.fit(&mesh.positions, landmarks)?;
        let skin = if plan == BodyPlan::Human {
            if mode != SkinMode::Auto {
                return Err("human uses authored skin weights; use auto".into());
            }
            let profile =
                serde_json::from_value(out.doc["meshes"][0]["extras"]["age_human_v1"].clone())
                    .map_err(|e| format!("human requires an AGE human template export: {e}"))?;
            let built = super::human::build(profile)?;
            if !expression::channels(profile).is_empty() {
                expressions = Some(profile);
            }
            let original = &built.model.meshes[0];
            if mesh.positions != original.positions
                || mesh.indices != original.indices
                || hints.regions != built.hints.regions
            {
                return Err(
                    "human template geometry or regions changed; re-export the original template"
                        .into(),
                );
            }
            built.skin.bind(&rig)?
        } else {
            SkinBinding::bind_regions(
                &rig,
                &mesh.positions,
                &mesh.indices,
                mode,
                if matches!(mode, SkinMode::Smooth | SkinMode::Rigid) {
                    &[]
                } else {
                    &hints.regions
                },
            )?
        };
        (rig, skin)
    } else {
        let rig =
            super::templates::generate(plan, super::binding::bounds(&mesh.positions)?, landmarks)?;
        let skin = SkinBinding::bind(&rig, &mesh.positions, &mesh.indices, mode)?;
        (rig, skin)
    };
    let influences = skin
        .geometry
        .influences
        .as_deref()
        .ok_or("missing generated weights")?;
    out.bin.resize(out.bin.len().next_multiple_of(4), 0);
    if let Some(spec) = expressions {
        if document
            .meshes()
            .flat_map(|m| m.primitives())
            .any(|p| p.get(&Semantic::Normals).is_none())
        {
            return Err("human facial deltas require base normals".into());
        }
        out.morphs(&skin.geometry.targets, &mesh.spans, spec, &rig)?;
    }
    let mut written = BTreeMap::new();
    for (i, span) in mesh.spans.into_iter().enumerate() {
        // Primitives split only by material can share a POSITION accessor.
        let (joints, weights) = *written.entry(span.start).or_insert_with(|| {
            let rows = &influences[span];
            let j = out.accessor(
                rows.len(),
                "VEC4",
                5123,
                rows.iter()
                    .flat_map(|v| v.joints)
                    .flat_map(u16::to_le_bytes),
            );
            let w = out.floats(rows.len(), "VEC4", rows.iter().flat_map(|v| v.weights));
            (j, w)
        });
        let attrib = &mut out.doc["meshes"][0]["primitives"][i]["attributes"];
        attrib["JOINTS_0"] = json!(joints);
        attrib["WEIGHTS_0"] = json!(weights);
    }
    out.skeleton(&rig, &skin.inverse_bind)?;
    out.animations(&rig, expressions)?;
    out.finish()
}

fn check_source(doc: &Document, out: &Output) -> Result<(), String> {
    if doc.buffers().len() != 1
        || doc.buffers().any(|b| {
            !matches!(b.source(), gltf::buffer::Source::Bin)
                || out
                    .bin
                    .len()
                    .checked_sub(b.length())
                    .is_none_or(|pad| pad > 3)
        })
        || doc
            .images()
            .any(|i| matches!(i.source(), gltf::image::Source::Uri { .. }))
    {
        return Err("expected one BIN buffer and embedded images, no URIs".into());
    }
    if doc.nodes().len() != 1
        || doc.meshes().len() != 1
        || doc.scenes().len() != 1
        || out.doc["scenes"][0]["nodes"] != json!([0])
    {
        return Err("expected a single scene with one root mesh node".into());
    }
    let node = doc.nodes().next().unwrap();
    let raw = &out.doc["nodes"][0];
    if node.mesh().is_none()
        || node.children().len() != 0
        || node.camera().is_some()
        || raw.get("extensions").is_some()
        || doc.animations().len() != 0
        || doc.skins().len() != 0
        || node.skin().is_some()
        || node.weights().is_some()
        || doc.meshes().next().unwrap().weights().is_some()
    {
        return Err("expected a static mesh without skins, animation, instancing or morphs".into());
    }
    let identity = |field: &str, expected: &[f64]| {
        raw.get(field).is_none_or(|v| {
            v.as_array().is_some_and(|a| {
                a.len() == expected.len()
                    && a.iter().zip(expected).all(|(x, y)| x.as_f64() == Some(*y))
            })
        })
    };
    if (raw.get("matrix").is_some()
        && ["translation", "rotation", "scale"]
            .iter()
            .any(|&k| raw.get(k).is_some()))
        || !identity("matrix", &Mat4::IDENTITY.to_cols_array().map(f64::from))
        || !identity("translation", &[0.; 3])
        || !identity("scale", &[1.; 3])
        || !(identity("rotation", &[0., 0., 0., 1.]) || identity("rotation", &[0., 0., 0., -1.]))
    {
        return Err("bake the mesh node transform before binding (identity required)".into());
    }
    for view in doc.views() {
        if view
            .offset()
            .checked_add(view.length())
            .is_none_or(|end| end > view.buffer().length())
        {
            return Err("buffer view exceeds the BIN span".into());
        }
    }
    for a in doc.accessors() {
        let view = a
            .view()
            .ok_or("expected a dense buffer view per accessor")?;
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
    Ok(())
}

#[derive(Default)]
struct Geometry {
    positions: Vec<[f32; 3]>,
    indices: Vec<u32>,
    spans: Vec<Range<usize>>,
}

fn geometry(doc: &Document, bin: &[u8]) -> Result<Geometry, String> {
    let mut geo = Geometry::default();
    let mut spans = BTreeMap::new();
    for p in doc.meshes().next().unwrap().primitives() {
        let position = p.get(&Semantic::Positions).ok_or("missing POSITION")?;
        if p.mode() != gltf::mesh::Mode::Triangles
            || position.data_type() != DataType::F32
            || position.dimensions() != Dimensions::Vec3
            || position.normalized()
            || p.morph_targets().len() != 0
            || p.attributes().any(|(key, a)| {
                a.count() != position.count()
                    || matches!(key, Semantic::Joints(_) | Semantic::Weights(_))
            })
        {
            return Err(format!(
                "primitive {} needs static triangles, float VEC3 positions and matching attributes",
                p.index()
            ));
        }
        let reader = p.reader(|_| Some(bin));
        let span = match spans.entry(position.index()) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                let start = geo.positions.len();
                if position.count() > 1_000_000 - start {
                    return Err("GLB exceeds 1M vertices".into());
                }
                geo.positions
                    .extend(reader.read_positions().ok_or("unreadable positions")?);
                entry.insert(start..geo.positions.len())
            }
        };
        let count = p.indices().map_or(position.count(), |a| a.count());
        if count % 3 != 0 || count > 3_000_000 - geo.indices.len() {
            return Err("expected triangle lists totalling at most 3M indices".into());
        }
        if let Some(a) = p.indices() {
            if a.normalized()
                || a.dimensions() != Dimensions::Scalar
                || !matches!(a.data_type(), DataType::U8 | DataType::U16 | DataType::U32)
            {
                return Err("expected unsigned scalar triangle indices".into());
            }
            for i in reader
                .read_indices()
                .ok_or("unreadable indices")?
                .into_u32()
            {
                if i as usize >= span.len() {
                    return Err("primitive index out of range".into());
                }
                geo.indices.push(span.start as u32 + i);
            }
        } else {
            geo.indices.extend(span.start as u32..span.end as u32);
        }
        geo.spans.push(span.clone());
    }
    Ok(geo)
}

struct Output {
    doc: Value,
    bin: Vec<u8>,
}

impl Output {
    fn finish(mut self) -> Result<Vec<u8>, String> {
        self.doc["buffers"][0]["byteLength"] = json!(self.bin.len());
        let json = serde_json::to_vec(&self.doc).map_err(|e| e.to_string())?;
        if self.doc["meshes"][0]["extras"]
            .get("age_human_v1")
            .is_some()
            && (json.len() > 4 << 20
                || 28 + json.len().next_multiple_of(4) + self.bin.len().next_multiple_of(4)
                    > 128 << 20)
        {
            return Err("human GLB exceeds the 4 MiB JSON or 128 MiB import budget".into());
        }
        if json.len() + self.bin.len() + 31 > u32::MAX as usize {
            return Err("GLB exceeds the 32-bit container size".into());
        }
        Glb {
            header: gltf::binary::Header {
                magic: *b"glTF",
                version: 2,
                length: 0,
            },
            json: json.into(),
            bin: Some(self.bin.into()),
        }
        .to_vec()
        .map_err(|e| e.to_string())
    }

    // Each new stream starts on a four-byte boundary. The static figure's
    // final index buffer can end on two bytes and is padded before binding.
    fn accessor(
        &mut self,
        count: usize,
        ty: &str,
        component: u32,
        bytes: impl Iterator<Item = u8>,
    ) -> usize {
        let start = self.bin.len();
        self.bin.extend(bytes);
        let views = self.doc["bufferViews"].as_array_mut().unwrap();
        let view = views.len();
        views.push(json!({"buffer":0,"byteOffset":start,"byteLength":self.bin.len()-start}));
        let accessors = self.doc["accessors"].as_array_mut().unwrap();
        accessors
            .push(json!({"bufferView":view,"componentType":component,"count":count,"type":ty}));
        accessors.len() - 1
    }

    fn floats(&mut self, count: usize, ty: &str, stream: impl Iterator<Item = f32>) -> usize {
        self.accessor(count, ty, 5126, stream.flat_map(f32::to_le_bytes))
    }

    fn skin_maps(&mut self, maps: crate::render3d::MaterialMaps) -> Result<(), String> {
        use image::{
            codecs::png::{CompressionType, FilterType, PngEncoder},
            ExtendedColorType, ImageEncoder,
        };
        let mut images = vec![];
        for (name, map) in [
            ("albedo", maps.albedo),
            ("normal", maps.normal),
            ("orm", maps.roughness),
        ] {
            let m = map.ok_or_else(|| format!("missing skin {name}"))?;
            let start = self.bin.len().next_multiple_of(4);
            self.bin.resize(start, 0);
            PngEncoder::new_with_quality(
                &mut self.bin,
                CompressionType::Default,
                FilterType::Adaptive,
            )
            .write_image(
                m.rgba.as_slice(),
                m.width,
                m.height,
                ExtendedColorType::Rgba8,
            )
            .map_err(|e| format!("skin {name} PNG: {e}"))?;
            let views = self.doc["bufferViews"].as_array_mut().unwrap();
            let index = views.len();
            views.push(json!({"buffer":0,"byteOffset":start,"byteLength":self.bin.len()-start}));
            images.push(json!({"name":name,"bufferView":index,"mimeType":"image/png"}));
        }
        self.doc["images"] = Value::Array(images);
        self.doc["textures"] = json!([{"source":0},{"source":1},{"source":2}]);
        let material = &mut self.doc["materials"][0];
        material["extras"]["age_skin_scatter"] = json!(true);
        material["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index":0});
        material["normalTexture"] = json!({"index":1});
        // AO and metallic/roughness use different channels of one linear PNG.
        // Its alpha remains available to AGE for skin scattering.
        material["occlusionTexture"] = json!({"index":2});
        material["pbrMetallicRoughness"]["metallicRoughnessTexture"] = json!({"index":2});
        Ok(())
    }

    fn morphs(
        &mut self,
        targets: &[crate::assets::glb::MorphTarget],
        spans: &[Range<usize>],
        spec: Profile,
        rig: &Rig,
    ) -> Result<(), String> {
        let channels = expression::channels(spec);
        if targets.len() != channels.len() {
            return Err("human facial target count mismatch".into());
        }
        self.doc["meshes"][0]["weights"] = json!(expression::weights(
            spec,
            rig,
            &rig.sample("", 0.)?,
            0.,
            None,
            None,
            None
        )?);
        self.doc["meshes"][0]["extras"]["targetNames"] = json!(channels);
        let mut written = BTreeMap::<usize, Value>::new();
        for (i, span) in spans.iter().enumerate() {
            if !written.contains_key(&span.start) {
                let mut values = vec![];
                for target in targets {
                    let positions = target
                        .positions
                        .as_deref()
                        .and_then(|v| v.get(span.clone()))
                        .ok_or("missing human facial POSITION deltas")?;
                    let normals = target
                        .normals
                        .as_deref()
                        .and_then(|v| v.get(span.clone()))
                        .ok_or("missing human facial NORMAL deltas")?;
                    let mut min = [f32::INFINITY; 3];
                    let mut max = [f32::NEG_INFINITY; 3];
                    for row in positions {
                        for k in 0..3 {
                            min[k] = min[k].min(row[k]);
                            max[k] = max[k].max(row[k]);
                        }
                    }
                    let pos = self.floats(span.len(), "VEC3", positions.iter().flatten().copied());
                    self.doc["accessors"][pos]["min"] = json!(min);
                    self.doc["accessors"][pos]["max"] = json!(max);
                    let norm = self.floats(span.len(), "VEC3", normals.iter().flatten().copied());
                    values.push(json!({"POSITION":pos,"NORMAL":norm}));
                }
                written.insert(span.start, Value::Array(values));
            }
            self.doc["meshes"][0]["primitives"][i]["targets"] = written[&span.start].clone();
        }
        Ok(())
    }

    fn skeleton(&mut self, rig: &Rig, inverse: &[Mat4]) -> Result<(), String> {
        let bind = rig.sample("", 0.)?;
        let ibm = self.floats(
            inverse.len(),
            "MAT4",
            inverse.iter().flat_map(|m| m.to_cols_array()),
        );
        let mut children = vec![Vec::new(); rig.bone_count()];
        for i in 1..rig.bone_count() {
            let p = rig.parent_index(i).ok_or("expected one skeleton root")?;
            children[p].push(i + 1);
        }
        self.doc["nodes"][0]["skin"] = json!(0);
        let nodes = self.doc["nodes"].as_array_mut().unwrap();
        for (i, kids) in children.iter().enumerate() {
            let offset = local(&bind, rig.parent_index(i), i).w_axis.truncate();
            let mut node = json!({"name":rig.bone_name(i),"translation":offset.to_array()});
            if !kids.is_empty() {
                node["children"] = json!(kids);
            }
            nodes.push(node);
        }
        self.doc["skins"] = json!([{"skeleton":1,"inverseBindMatrices":ibm,
            "joints":(1..=rig.bone_count()).collect::<Vec<_>>()}]);
        self.doc["scenes"][0]["nodes"] = json!([0, 1]);
        self.doc["scene"] = json!(0);
        Ok(())
    }

    fn animations(&mut self, rig: &Rig, expressions: Option<Profile>) -> Result<(), String> {
        use crate::assets::node_animation::{MAX_CHANNELS, MAX_SAMPLES};
        let bind_pose = rig.sample("", 0.)?;
        let serialized = serde_json::to_value(rig).map_err(|e| e.to_string())?;
        let mut clips = Vec::new();
        let (mut total_channels, mut total_samples) = (0, 0);
        for (name, clip) in serialized["clips"]
            .as_object()
            .ok_or("missing template clips")?
        {
            let duration = clip["duration"].as_f64().ok_or("missing clip duration")? as f32;
            let steps = (duration * 30.).round() as usize;
            let times: Vec<_> = (0..=steps)
                .map(|i| duration * (i as f32 / steps as f32))
                .collect();
            let frames: Vec<_> = times
                .iter()
                .map(|&t| rig.sample(name, t))
                .collect::<Result<_, _>>()?;
            let input = self.floats(times.len(), "SCALAR", times.iter().copied());
            self.doc["accessors"][input]["min"] = json!([0.]);
            self.doc["accessors"][input]["max"] = json!([duration]);
            let (mut samplers, mut channels) = (Vec::new(), Vec::new());
            let mut add = |node: usize, path: &str, output: usize| {
                channels.push(json!({"sampler":samplers.len(),"target":{"node":node,"path":path}}));
                samplers.push(json!({"input":input,"output":output,"interpolation":"LINEAR"}));
            };
            for i in 0..rig.bone_count() {
                let parent = rig.parent_index(i);
                let mut rotations = Vec::with_capacity(times.len());
                let mut last = Quat::IDENTITY;
                for pose in &frames {
                    let q = Quat::from_mat4(&local(pose, parent, i)).normalize();
                    // Avoid quaternion sign jumps, especially across full wheel turns.
                    last = if q.dot(last) < 0. { -q } else { q };
                    rotations.push(last);
                }
                if rotations.iter().any(|q| q.xyz().length_squared() > 1e-10) {
                    let output = self.floats(
                        times.len(),
                        "VEC4",
                        rotations.iter().flat_map(|q| q.to_array()),
                    );
                    add(i + 1, "rotation", output);
                }
                if parent.is_none() && frames.iter().any(|p| p[i].w_axis != bind_pose[i].w_axis) {
                    let output = self.floats(
                        times.len(),
                        "VEC3",
                        frames
                            .iter()
                            .flat_map(|p| p[i].w_axis.truncate().to_array()),
                    );
                    add(i + 1, "translation", output);
                }
            }
            total_samples += channels.len() * times.len();
            if let Some(spec) = expressions {
                let times = match spec.expressions {
                    Some(clock) => expression_times(times, clock, duration),
                    None => times,
                };
                let times = match &spec.action {
                    Some(action) => action_times(times, action, duration)?,
                    None => times,
                };
                total_samples += times.len();
                let input = self.floats(times.len(), "SCALAR", times.iter().copied());
                self.doc["accessors"][input]["min"] = json!([0.]);
                self.doc["accessors"][input]["max"] = json!([duration]);
                // glTF uses flattened SCALAR rows in target order, one set per key.
                let mut values = Vec::new();
                for &t in &times {
                    let pose = rig.sample(name, t)?;
                    values.extend(expression::weights(spec, rig, &pose, t, None, None, None)?);
                }
                let weights = self.floats(values.len(), "SCALAR", values.into_iter());
                channels
                    .push(json!({"sampler":samplers.len(),"target":{"node":0,"path":"weights"}}));
                samplers.push(json!({"input":input,"output":weights,"interpolation":"LINEAR"}));
            }
            total_channels += channels.len();
            if total_channels > MAX_CHANNELS || total_samples > MAX_SAMPLES {
                return Err(format!("generated animation exceeds import budget: {total_channels} channels, {total_samples} keys"));
            }
            clips.push(json!({"name":name, "samplers":samplers, "channels":channels}));
        }
        self.doc["animations"] = Value::Array(clips);
        Ok(())
    }
}

// Keep short consonants exact even when they land between 30 Hz pose keys.
// Add coarticulation boundaries and repeat keys only inside this clip.
fn action_times(mut times: Vec<f32>, action: &Action, duration: f32) -> Result<Vec<f32>, String> {
    use crate::assets::node_animation::MAX_SAMPLES;
    action.validate()?;
    let keys = action.keys();
    let Some(end) = keys.last().map(|k| k.time) else {
        return Ok(times);
    };
    let repeats = if action.looping {
        (duration / end).ceil() as usize
    } else {
        1
    };
    if repeats > MAX_SAMPLES / keys.len() {
        return Err("inline viseme loop exceeds key budget".into());
    }
    for i in 0..repeats {
        let offset = end * i as f32;
        for (j, key) in keys.iter().enumerate() {
            let t = offset + key.time;
            if j > 0 {
                let width = (key.time - keys[j - 1].time).min(0.085);
                // GLB weights interpolate linearly. Capture the eased curve
                // on either side of its midpoint as well as the hold.
                for k in [1., 0.75, 0.25] {
                    times.push(t - k * width);
                }
            } else if key.time > 0. {
                times.push(t - 0.0001);
            }
            times.push(t);
        }
        times.push(offset + end + 0.0001);
    }
    times.retain(|&t| t >= 0. && t <= duration);
    times.sort_unstable_by(f32::total_cmp);
    times.dedup_by(|a, b| *a == *b);
    Ok(times)
}

// A blink can be as short as 60 ms. Sample boundaries, eyelid travel and
// peak explicitly while keeping the skeletal channel clocks at 30 Hz.
fn expression_times(mut times: Vec<f32>, spec: Expressions, duration: f32) -> Vec<f32> {
    let cycles = (duration / spec.blink_period).ceil() as usize;
    for n in 0..=cycles {
        let peak = (n as f32 + 0.5 - spec.phase) * spec.blink_period;
        for k in -4..=4 {
            let t = peak + k as f32 * spec.blink_duration * 0.125;
            if t > 1e-5 && t < duration - 1e-5 {
                times.push(t);
            }
        }
    }
    times.sort_unstable_by(f32::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
    times
}

fn local(pose: &[Mat4], parent: Option<usize>, i: usize) -> Mat4 {
    parent.map_or(pose[i], |p| pose[p].inverse() * pose[i])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{
        glb::DeformAsset,
        node_animation::deformation::{DeformAnimation, DeformPhase},
    };

    #[test]
    fn baked_actions_sample_consonants_between_skeletal_keys() {
        let action: Action = serde_json::from_value(json!({"looping":true,"visemes":[
            {"time":0,"viseme":"sil"},{"time":0.101,"viseme":"pp"},
            {"time":0.113,"viseme":"aa"},{"time":0.25,"viseme":"sil"}
        ]}))
        .unwrap();
        let times = action_times(vec![0., 0.5], &action, 0.5).unwrap();
        assert_eq!(times.first(), Some(&0.));
        assert_eq!(times.last(), Some(&0.5));
        assert!(times.windows(2).all(|w| w[0] < w[1]));
        for &t in &[0.101, 0.113, 0.351, 0.363] {
            assert!(times.iter().any(|x| (*x - t).abs() < 1e-6));
        }
        assert!(action.sample(0.101)[19] > 0.99);
        assert!(action.sample(0.113)[3] > 0.9);
        let tiny: Action = serde_json::from_value(json!({"looping":true,"visemes":[
            {"time":0,"viseme":"pp"},{"time":1e-9,"viseme":"aa"}
        ]}))
        .unwrap();
        assert!(action_times(vec![0., 2.], &tiny, 2.).is_err());
    }

    fn fixture(change: impl FnOnce(&mut Value)) -> Vec<u8> {
        let mut bin: Vec<u8> = [
            0.0, 0., 0., 1., 0., 0., 0., 2., 0., 0., 0., 0.5, 0., 0., 1., 0., 0., 1., 1., 1.,
        ]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
        bin.extend([0, 1, 2, 0, 2, 3].into_iter().flat_map(u16::to_le_bytes));
        let mut doc = json!({
            "asset":{"version":"2.0"}, "scene":0, "scenes":[{"nodes":[0]}],
            "nodes":[{"mesh":0}], "buffers":[{"byteLength":92}],
            "bufferViews":[{"buffer":0,"byteLength":48},{"buffer":0,"byteOffset":48,"byteLength":32},
                {"buffer":0,"byteOffset":80,"byteLength":12}],
            "accessors":[
                {"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[0,0,0],"max":[1,2,0.5]},
                {"bufferView":1,"componentType":5126,"count":4,"type":"VEC2"},
                {"bufferView":2,"componentType":5123,"count":3,"type":"SCALAR"},
                {"bufferView":2,"byteOffset":6,"componentType":5123,"count":3,"type":"SCALAR"}
            ],
            "materials":[{"name":"ochre"},{"name":"ivory"}],
            "meshes":[{"primitives":[
                {"attributes":{"POSITION":0,"TEXCOORD_0":1},"indices":2,"material":0},
                {"attributes":{"POSITION":0,"TEXCOORD_0":1},"indices":3,"material":1}
            ]}]
        });
        change(&mut doc);
        Glb {
            header: gltf::binary::Header {
                magic: *b"glTF",
                version: 2,
                length: 0,
            },
            json: serde_json::to_vec(&doc).unwrap().into(),
            bin: Some(bin.into()),
        }
        .to_vec()
        .unwrap()
    }

    #[test]
    fn round_trip_skin_and_local_animation_without_replacing_materials() {
        let src = fixture(|_| {});
        let bytes = bind_glb(&src, BodyPlan::Humanoid, &BTreeMap::new()).unwrap();
        let asset = DeformAsset::from_glb(&bytes).unwrap();
        assert_eq!(asset.skins[0].joints.len(), 22);
        assert_eq!(asset.nodes[0].skin, Some(0));
        for p in &asset.meshes[0].primitives {
            assert_eq!(p.as_ref().unwrap().influences.as_ref().unwrap().len(), 4);
        }
        let out = Glb::from_slice(&bytes).unwrap();
        let doc: Value = serde_json::from_slice(&out.json).unwrap();
        let bin = out.bin.unwrap();
        assert_eq!(&bin[..92], &Glb::from_slice(&src).unwrap().bin.unwrap()[..]);
        assert_eq!(doc["materials"][1]["name"], "ivory");
        assert_eq!(
            doc["meshes"][0]["primitives"][1]["attributes"]["TEXCOORD_0"],
            1
        );
        let anim = DeformAnimation::from_parts(&doc, &bin, &asset).unwrap();
        assert_eq!(anim.clips.len(), 2);
        let rig = super::super::templates::generate(
            BodyPlan::Humanoid,
            [[0., 0., 0.], [1., 2., 0.5]],
            &BTreeMap::new(),
        )
        .unwrap();
        for (index, clip) in anim.clips.iter().enumerate() {
            let at = DeformPhase {
                clip: Some(index),
                seconds: 0.4,
                looping: true,
            };
            let pose = anim.sample(at, None, 0.).unwrap();
            for (a, b) in pose.worlds[1..]
                .iter()
                .zip(rig.sample(&clip.name, 0.4).unwrap())
            {
                assert!(a.abs_diff_eq(b, 1e-4));
            }
        }
        assert!(bind_glb(&bytes, BodyPlan::Humanoid, &BTreeMap::new()).is_err());
    }

    #[test]
    fn refuses_external_images_nonidentity_transforms_and_invalid_spans() {
        let bind = |b: &[u8]| bind_glb(b, BodyPlan::Quadruped, &BTreeMap::new());
        assert!(bind(&fixture(|d| d["images"] = json!([{"uri":"texture.png"}]))).is_err());
        assert!(bind(&fixture(|d| d["nodes"][0]["scale"] = json!([2, 1, 1]))).is_err());
        assert!(bind(&fixture(|d| d["accessors"][0]["count"] = json!(300))).is_err());
        assert!(bind(&[]).is_err());
    }

    #[test]
    fn procedural_examples_bind_with_standard_glb_attributes() {
        for plan in [BodyPlan::Humanoid, BodyPlan::Quadruped, BodyPlan::Vehicle] {
            let input = figure_glb(plan).unwrap();
            let bytes = bind_glb(&input, plan, &BTreeMap::new()).unwrap();
            let asset = DeformAsset::from_glb(&bytes).unwrap();
            let glb = Glb::from_slice(&bytes).unwrap();
            let doc: Value = serde_json::from_slice(&glb.json).unwrap();
            let attrs = &doc["meshes"][0]["primitives"][0]["attributes"];
            for name in ["NORMAL", "TEXCOORD_0", "COLOR_0", "JOINTS_0", "WEIGHTS_0"] {
                assert!(attrs[name].is_number());
            }
            let anim = DeformAnimation::from_parts(&doc, &glb.bin.unwrap(), &asset).unwrap();
            assert_eq!(
                anim.clips[0].name,
                if plan == BodyPlan::Vehicle {
                    "drive"
                } else {
                    "walk"
                }
            );
        }
    }
}
