//! Repack only animation streams. Preserve static views byte-for-byte, even
//! when an exporter shares an accessor or interleaves it with motion data.
use super::{curve::Stream, index, list, Plan, GLB_BYTES, JSON_BYTES};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

// The GLB core has exactly these non-animation accessor references. Reject
// unhandled extensions before moving indices rather than guessing their layout.
fn static_refs(doc: &mut Value) -> Result<Vec<&mut Value>, String> {
    let mut refs = Vec::new();
    for (table, items) in doc.as_object_mut().ok_or("missing GLB object")? {
        for item in items.as_array_mut().into_iter().flatten() {
            if table == "skins" {
                if let Some(v) = item.get_mut("inverseBindMatrices") {
                    refs.push(v);
                }
            } else if table == "meshes" {
                for p in item
                    .get_mut("primitives")
                    .and_then(Value::as_array_mut)
                    .ok_or("no primitives")?
                {
                    for (key, field) in p.as_object_mut().ok_or("invalid primitive")? {
                        match key.as_str() {
                            "indices" => refs.push(field),
                            "attributes" => refs.extend(
                                field
                                    .as_object_mut()
                                    .ok_or("invalid attributes")?
                                    .values_mut(),
                            ),
                            "targets" => {
                                for set in field.as_array_mut().ok_or("invalid morph targets")? {
                                    refs.extend(
                                        set.as_object_mut()
                                            .ok_or("invalid morph attributes")?
                                            .values_mut(),
                                    );
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    Ok(refs)
}

struct Output {
    views: Vec<Value>,
    accessors: Vec<Value>,
    bytes: Vec<u8>,
    // A shared time accessor may require different knots for each curve.
    written: BTreeMap<(usize, Vec<usize>, usize, bool), usize>,
}

impl Output {
    fn start(&mut self, len: usize) -> Result<usize, String> {
        let start = self.bytes.len().next_multiple_of(4);
        if self.views.len() >= 16384 || len == 0 || len > GLB_BYTES.saturating_sub(start) {
            return Err("repacked data exceeds GLB buffer/view budget".into());
        }
        self.bytes.resize(start, 0);
        Ok(start)
    }

    fn static_data(doc: &Value, bin: &[u8], dest: &mut Value) -> Result<Self, String> {
        let mut animated = BTreeSet::new();
        for clip in list(doc, "animations")? {
            for sampler in list(clip, "samplers")? {
                animated.insert(index(&sampler["input"])?);
                animated.insert(index(&sampler["output"])?);
            }
        }
        let refs = static_refs(dest)?;
        for id in &refs {
            animated.remove(&index(id)?);
        }
        let mut out = Self {
            bytes: vec![],
            views: vec![],
            accessors: vec![],
            written: BTreeMap::new(),
        };
        let mut ids = BTreeMap::new();
        let mut keep = BTreeSet::new();
        for (i, a) in list(doc, "accessors")?.iter().enumerate() {
            if !animated.contains(&i) {
                if a.get("sparse").is_some() {
                    return Err("sparse accessors are unsupported".into());
                }
                keep.insert(index(&a["bufferView"])?);
                ids.insert(i, out.accessors.len());
                out.accessors.push(a.clone());
            }
        }
        for id in refs {
            *id = json!(ids.get(&index(id)?).ok_or("unknown static accessor")?);
        }
        for image in list(doc, "images")? {
            if image.get("uri").is_some() {
                return Err("expected embedded GLB images".into());
            }
            keep.insert(index(&image["bufferView"])?);
        }
        let mut views = BTreeMap::new();
        for id in keep {
            let mut view = doc["bufferViews"][id].clone();
            let offset = view.get("byteOffset").map(index).transpose()?.unwrap_or(0);
            let size = index(&view["byteLength"])?;
            if view["buffer"] != 0 || offset.checked_add(size).is_none_or(|end| end > bin.len()) {
                return Err("invalid static buffer view".into());
            }
            view["byteOffset"] = json!(out.start(size)?);
            out.bytes.extend_from_slice(&bin[offset..offset + size]);
            views.insert(id, out.views.len());
            out.views.push(view);
        }
        let images = dest
            .get_mut("images")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten();
        for item in out.accessors.iter_mut().chain(images) {
            item["bufferView"] = json!(views[&index(&item["bufferView"])?]);
        }
        Ok(out)
    }

    fn stream(
        &mut self,
        doc: &Value,
        bin: &[u8],
        id: usize,
        keys: &[usize],
        arity: usize,
        clock: bool,
    ) -> Result<usize, String> {
        let key = (id, keys.to_vec(), arity, clock);
        if let Some(&mapped) = self.written.get(&key) {
            return Ok(mapped);
        }
        let data = Stream::read(doc, bin, id)?;
        let count = keys.len() * arity;
        let len = count * data.width * 4;
        let start = self.start(len)?;
        let mut min = [f32::INFINITY; 4];
        let mut max = [f32::NEG_INFINITY; 4];
        for &i in keys {
            for j in i * arity..(i + 1) * arity {
                let bytes = data.bytes(j);
                self.bytes.extend_from_slice(bytes);
                for (k, v) in bytes.chunks_exact(4).enumerate() {
                    let v = f32::from_le_bytes(v.try_into().unwrap());
                    min[k] = min[k].min(v);
                    max[k] = max[k].max(v);
                }
            }
        }
        let mut a = doc["accessors"][id].clone();
        a.as_object_mut().unwrap().remove("byteOffset");
        a["bufferView"] = json!(self.views.len());
        a["count"] = json!(count);
        if clock || a.get("min").is_some() {
            a["min"] = json!(&min[..data.width]);
        }
        if clock || a.get("max").is_some() {
            a["max"] = json!(&max[..data.width]);
        }
        self.views
            .push(json!({"buffer":0,"byteOffset":start,"byteLength":len}));
        let result = self.accessors.len();
        self.accessors.push(a);
        self.written.insert(key, result);
        Ok(result)
    }
}

pub(super) fn encode(doc: Value, bin: &[u8], plan: Plan) -> Result<Vec<u8>, String> {
    for ext in list(&doc, "extensionsUsed")?
        .iter()
        .chain(list(&doc, "extensionsRequired")?)
    {
        let name = ext.as_str().ok_or("invalid GLB extension")?;
        if !name.starts_with("KHR_materials_")
            && !matches!(
                name,
                "KHR_texture_transform" | "KHR_lights_punctual" | "KHR_mesh_quantization"
            )
        {
            return Err(format!("unsupported GLB extension during repack: {name}"));
        }
    }
    let mut dest = doc.clone();
    let mut out = Output::static_data(&doc, bin, &mut dest)?;
    let mut clips = Vec::new();
    for (ci, curves) in plan.into_iter().enumerate() {
        if curves.is_empty() {
            continue;
        }
        let mut clip = doc["animations"][ci].clone();
        if clip.get("name").is_none() || clip["name"] == "" {
            clip["name"] = json!(format!("animation_{ci}"));
        }
        let mut samplers = Vec::new();
        let mut channels = Vec::new();
        for (i, keys) in curves.into_iter().enumerate() {
            if keys.is_empty() {
                continue;
            }
            let mut ch = clip["channels"][i].clone();
            let mut sampler = clip["samplers"][index(&ch["sampler"])?].clone();
            let input = index(&sampler["input"])?;
            let output = index(&sampler["output"])?;
            let arity = index(&doc["accessors"][output]["count"])?
                / index(&doc["accessors"][input]["count"])?;
            sampler["input"] = json!(out.stream(&doc, bin, input, &keys, 1, true)?);
            sampler["output"] = json!(out.stream(&doc, bin, output, &keys, arity, false)?);
            ch["sampler"] = json!(samplers.len());
            samplers.push(sampler);
            channels.push(ch);
        }
        clip["samplers"] = Value::Array(samplers);
        clip["channels"] = Value::Array(channels);
        clips.push(clip);
    }
    if out.accessors.len() > 16384 {
        return Err("repacked GLB exceeds 16384 accessors".into());
    }
    if clips.is_empty() {
        dest.as_object_mut().unwrap().remove("animations");
    } else {
        dest["animations"] = Value::Array(clips);
    }
    dest["bufferViews"] = Value::Array(out.views);
    dest["accessors"] = Value::Array(out.accessors);
    dest["buffers"][0]["byteLength"] = json!(out.bytes.len());
    let json = serde_json::to_vec(&dest).map_err(|e| e.to_string())?;
    if json.len() > JSON_BYTES
        || json.len().next_multiple_of(4) + out.bytes.len().next_multiple_of(4) + 28 > GLB_BYTES
    {
        return Err("repacked GLB exceeds import byte limits".into());
    }
    gltf::Glb {
        header: gltf::binary::Header {
            magic: *b"glTF",
            version: 2,
            length: 0,
        },
        json: json.into(),
        bin: Some(out.bytes.into()),
    }
    .to_vec()
    .map_err(|e| e.to_string())
}
