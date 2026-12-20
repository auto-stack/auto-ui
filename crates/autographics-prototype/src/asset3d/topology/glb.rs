//! Rebuild a static GLB. Only selected vertex rows, remapped indices and
//! embedded images are written, with no stale source buffers in the output.
use super::{Options, Reduced, Rows, Surface};
use crate::asset3d::import;
use gltf::{Accessor, Glb, Primitive, Semantic};
use serde_json::{json, Value};
use std::{collections::BTreeMap, rc::Rc};

const LIMIT: usize = 128 << 20;
const JSON_LIMIT: usize = 4 << 20;

#[derive(Default)]
pub(in crate::asset3d) struct Packed {
    pub(in crate::asset3d) views: Vec<Value>,
    pub(in crate::asset3d) accessors: Vec<Value>,
    pub(in crate::asset3d) bin: Vec<u8>,
}

impl Packed {
    pub(in crate::asset3d) fn view(
        &mut self,
        bytes: usize,
        target: Option<u32>,
    ) -> Result<usize, String> {
        let start = self.bin.len().next_multiple_of(4);
        if self.views.len() >= 16384 || bytes > LIMIT.saturating_sub(start) {
            return Err("repacked GLB exceeds 16384 buffer views or 128 MiB".into());
        }
        self.bin.resize(start, 0);
        self.bin.reserve(bytes);
        let mut v = json!({"buffer":0,"byteOffset":start,"byteLength":bytes});
        if let Some(t) = target {
            v["target"] = json!(t);
        }
        self.views.push(v);
        Ok(self.views.len() - 1)
    }

    fn attribute(
        &mut self,
        a: &Accessor<'_>,
        bytes: &[u8],
        src: &Value,
        keep: &[u32],
        positions: Option<&[[f32; 3]]>,
    ) -> Result<usize, String> {
        let rows = rows(a, bytes)?;
        let stride = rows.size.next_multiple_of(4);
        let view = self.view(stride * keep.len(), Some(34962))?;
        if rows.size != stride {
            self.views[view]["byteStride"] = json!(stride);
        }
        for &i in keep {
            self.bin.extend_from_slice(rows.row(i as usize));
            self.bin.resize(self.bin.len() + stride - rows.size, 0);
        }
        let mut acc = json!({"bufferView":view,"count":keep.len(),"componentType":src["componentType"],"type":src["type"]});
        if a.normalized() {
            acc["normalized"] = json!(true);
        }
        if let Some(p) = positions {
            let mut lo = p[keep[0] as usize];
            let mut hi = lo;
            for &i in keep {
                let v = p[i as usize];
                for k in 0..3 {
                    lo[k] = lo[k].min(v[k]);
                    hi[k] = hi[k].max(v[k]);
                }
            }
            acc["min"] = json!(lo);
            acc["max"] = json!(hi);
        }
        self.accessors.push(acc);
        Ok(self.accessors.len() - 1)
    }

    fn indices(&mut self, output: &Reduced) -> Result<usize, String> {
        self.triangles(output.source_vertices.len(), &output.indices)
    }

    pub(in crate::asset3d) fn triangles(
        &mut self,
        count: usize,
        indices: &[u32],
    ) -> Result<usize, String> {
        // Exclude the all-ones primitive restart index at each width.
        let (size, component) = if count <= 255 {
            (1, 5121)
        } else if count <= 65535 {
            (2, 5123)
        } else {
            (4, 5125)
        };
        let view = self.view(indices.len() * size, Some(34963))?;
        for i in indices {
            self.bin.extend_from_slice(&i.to_le_bytes()[..size]);
        }
        self.accessors.push(json!({"bufferView":view,"count":indices.len(),"componentType":component,"type":"SCALAR"}));
        Ok(self.accessors.len() - 1)
    }

    pub(in crate::asset3d) fn finish(self, mut doc: Value) -> Result<Vec<u8>, String> {
        doc["accessors"] = Value::Array(self.accessors);
        doc["bufferViews"] = Value::Array(self.views);
        doc["buffers"] = json!([{"byteLength":self.bin.len()}]);
        let text = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
        if text.len() > JSON_LIMIT
            || 28 + text.len().next_multiple_of(4) + self.bin.len().next_multiple_of(4) > LIMIT
        {
            return Err("output exceeds 4 MiB JSON or 128 MiB GLB".into());
        }
        Glb {
            header: gltf::binary::Header {
                magic: *b"glTF",
                version: 2,
                length: 0,
            },
            json: text.into(),
            bin: Some(self.bin.into()),
        }
        .to_vec()
        .map_err(|e| e.to_string())
    }
}

pub(in crate::asset3d) fn rows<'b>(a: &Accessor<'_>, bin: &'b [u8]) -> Result<Rows<'b>, String> {
    let view = a.view().ok_or("missing dense accessor view")?;
    let size = a.size();
    let stride = view.stride().unwrap_or(size);
    // import::check_layout proved that the final row fits in this view.
    Ok(Rows {
        bytes: &bin[view.offset() + a.offset()..view.offset() + view.length()],
        stride,
        size,
    })
}

pub(in crate::asset3d) fn primitive(
    p: &Primitive<'_>,
    bin: &[u8],
    options: Options,
) -> Result<(Reduced, Vec<[f32; 3]>), String> {
    if p.morph_targets().len() != 0
        || p.get(&Semantic::Joints(0)).is_some()
        || p.get(&Semantic::Weights(0)).is_some()
    {
        return Err("expected a static primitive without skin or morph targets".into());
    }
    let reader = p.reader(|_| Some(bin));
    let positions: Vec<_> = reader.read_positions().ok_or("missing POSITION")?.collect();
    let normals: Vec<_> = reader
        .read_normals()
        .map(Iterator::collect)
        .unwrap_or_default();
    let uv_set = p
        .attributes()
        .filter_map(|(k, _)| match k {
            Semantic::TexCoords(i) => Some(i),
            _ => None,
        })
        .min();
    let uv = uv_set
        .and_then(|i| reader.read_tex_coords(i))
        .map(|it| it.into_f32().collect::<Vec<_>>());
    let colors = reader
        .read_colors(0)
        .map(|it| it.into_rgba_f32().collect::<Vec<_>>());
    let indices = if p.indices().is_some() {
        reader
            .read_indices()
            .ok_or("missing triangle indices")?
            .into_u32()
            .collect::<Vec<_>>()
    } else {
        (0..positions.len() as u32).collect()
    };
    let mut more = Vec::new();
    for (key, a) in p.attributes() {
        match key {
            Semantic::Positions | Semantic::Normals | Semantic::Colors(0) => continue,
            Semantic::TexCoords(i) if Some(i) == uv_set => continue,
            _ => {}
        }
        let r = rows(&a, bin)?;
        if a.data_type() == gltf::accessor::DataType::F32 {
            for i in 0..a.count() {
                if r.row(i)
                    .chunks_exact(4)
                    .any(|v| !f32::from_le_bytes([v[0], v[1], v[2], v[3]]).is_finite())
                {
                    return Err(format!("non-finite {key:?}"));
                }
            }
        }
        more.push(r);
    }
    let surface = Surface {
        positions: &positions,
        normals: &normals,
        indices: &indices,
        uv: uv.as_deref(),
        colors: colors.as_deref(),
        weights: None,
        more,
    };
    let mut result = surface.reduce(&[options.ratio], options.weld)?;
    Ok((result.remove(0), positions))
}

fn checked(raw: &mut Value, bin: &[u8]) -> Result<gltf::Document, String> {
    if raw["asset"]["version"] != "2.0" {
        return Err("expected glTF 2.0".into());
    }
    let required = raw
        .as_object_mut()
        .ok_or("invalid GLB JSON")?
        .remove("extensionsRequired");
    if let Some(req) = &required {
        if req
            .as_array()
            .ok_or("invalid extensionsRequired")?
            .iter()
            .any(|s| s != "KHR_texture_transform" && s != "KHR_materials_emissive_strength")
        {
            return Err("unsupported required glTF extension".into());
        }
    }
    let doc = import::document(raw)?;
    if let Some(req) = required {
        raw["extensionsRequired"] = req;
    }
    if doc.buffers().len() != 1
        || !doc.buffers().all(|b| {
            matches!(b.source(), gltf::buffer::Source::Bin)
                && b.length() > 0
                && bin
                    .len()
                    .checked_sub(b.length())
                    .is_some_and(|pad| pad <= 3)
        })
    {
        return Err("expected one embedded BIN with matching length".into());
    }
    if doc.meshes().len() == 0
        || doc.animations().len() != 0
        || doc.skins().len() != 0
        || doc.nodes().any(|n| {
            n.skin().is_some()
                || n.weights().is_some()
                || raw["nodes"][n.index()].get("extensions").is_some()
        })
        || doc
            .meshes()
            .any(|m| m.weights().is_some() || m.primitives().len() == 0)
    {
        return Err(
            "expected static meshes without skins, animations, morphs or node extensions".into(),
        );
    }
    for view in doc.views() {
        if view.length() == 0
            || view
                .offset()
                .checked_add(view.length())
                .is_none_or(|end| end > view.buffer().length())
            || raw["bufferViews"][view.index()].get("extensions").is_some()
        {
            return Err(format!("invalid or extended buffer view {}", view.index()));
        }
    }
    import::check_layout(&doc)?;
    Ok(doc)
}

/// Shared static admission and embedded image relocation for offline edits.
pub(in crate::asset3d) fn begin(
    bytes: &[u8],
) -> Result<(Value, gltf::Document, &[u8], Packed), String> {
    if !(28..=LIMIT).contains(&bytes.len()) || bytes[8..12] != (bytes.len() as u32).to_le_bytes() {
        return Err("invalid GLB length or exceeds 128 MiB".into());
    }
    let glb = Glb::from_slice(bytes).map_err(|e| e.to_string())?;
    let bin = glb.bin.as_deref().ok_or("missing embedded BIN")?;
    if glb.json.len() > JSON_LIMIT
        || glb.json.len() % 4 != 0
        || bin.len() % 4 != 0
        || 28 + glb.json.len() + bin.len() != bytes.len()
    {
        return Err("expected JSON up to 4 MiB and one aligned BIN".into());
    }
    let mut raw: Value = serde_json::from_slice(&glb.json).map_err(|e| e.to_string())?;
    let doc = checked(&mut raw, bin)?;
    let mut out = Packed::default();
    let mut images = BTreeMap::new();
    for image in doc.images() {
        let gltf::image::Source::View { view, .. } = image.source() else {
            return Err("external images are unsupported, embed them in the GLB".into());
        };
        let id = if let Some(&id) = images.get(&view.index()) {
            id
        } else {
            let id = out.view(view.length(), None)?;
            out.bin
                .extend_from_slice(&bin[view.offset()..view.offset() + view.length()]);
            images.insert(view.index(), id);
            id
        };
        raw["images"][image.index()]["bufferView"] = json!(id);
    }
    Ok((raw, doc, &bytes[bytes.len() - bin.len()..], out))
}

/// Repack dense, static GLB geometry while retaining scene transforms,
/// primitive material assignments, all admitted vertex attributes, and
/// embedded image bytes. Returns the complete GLB and a per-primitive report.
pub fn process_glb(bytes: &[u8], options: Options) -> Result<(Vec<u8>, Value), String> {
    let (mut raw, doc, bin, mut out) = begin(bytes)?;
    let accessors: Vec<_> = doc.accessors().collect();
    let old = raw["accessors"].take();
    // A material split can share an attribute accessor. Retain sharing only
    // when both primitives selected precisely the same source rows.
    let mut attributes = BTreeMap::new();
    let mut indices = BTreeMap::new();
    let mut reports = vec![];
    let mut dropped = vec![];
    let (mut input_vertices, mut input_triangles, mut output_vertices, mut output_triangles) =
        (0, 0, 0, 0);
    for m in doc.meshes() {
        let mesh = &mut raw["meshes"][m.index()];
        let mut changed = false;
        for p in m.primitives() {
            let raw_p = &mut mesh["primitives"][p.index()];
            if raw_p.get("extensions").is_some() || p.attributes().len() > 16 {
                return Err("expected up to 16 attributes and no primitive extensions".into());
            }
            let (mut result, positions) = primitive(&p, bin, options)
                .map_err(|e| format!("mesh {} primitive {}: {e}", m.index(), p.index()))?;
            let keep: Rc<[u32]> = Rc::from(result.source_vertices.as_slice());
            let old_count = p.indices().map_or(positions.len(), |a| a.count());
            changed |= keep.len() != positions.len() || result.indices.len() != old_count;
            let attrs = raw_p["attributes"]
                .as_object_mut()
                .ok_or("missing attributes")?;
            if attrs.len() != p.attributes().len() {
                return Err("unrecognized vertex attribute".into());
            }
            for (name, id) in attrs {
                let i = id.as_u64().ok_or("invalid accessor id")? as usize;
                let a = accessors.get(i).ok_or("invalid accessor index")?;
                let pos = (name == "POSITION").then_some(positions.as_slice());
                let key = (i, pos.is_some(), Rc::clone(&keep));
                let index = if let Some(&v) = attributes.get(&key) {
                    v
                } else {
                    let v = out.attribute(a, bin, &old[i], &keep, pos)?;
                    attributes.insert(key, v);
                    v
                };
                *id = json!(index);
            }
            input_vertices += positions.len();
            input_triangles += old_count / 3;
            output_vertices += keep.len();
            output_triangles += result.indices.len() / 3;
            let index = if let Some(&v) = indices.get(&result.indices) {
                v
            } else {
                let v = out.indices(&result)?;
                indices.insert(result.indices, v);
                v
            };
            raw_p["indices"] = json!(index);
            result.report["mesh"] = json!(m.index());
            result.report["primitive"] = json!(p.index());
            reports.push(result.report);
        }
        // AGE's rig hints contain ranges in the original vertex order. Never
        // allow a modified surface to impersonate its unmodified template.
        if changed {
            if let Some(extras) = mesh.get_mut("extras").and_then(Value::as_object_mut) {
                let hints = extras.remove("age_binding_v1").is_some();
                let human = extras.remove("age_human_v1").is_some();
                if hints || human {
                    dropped.push(m.index());
                }
            }
        }
    }
    let packed = out.finish(raw)?;
    let report = json!({
        "format":"age.topology.v1","input_bytes":bytes.len(),"output_bytes":packed.len(),
        "input_vertices":input_vertices,"input_triangles":input_triangles,
        "output_vertices":output_vertices,"output_triangles":output_triangles,
        "weld":options.weld,"ratio":options.ratio,"dropped_binding_hints":dropped,"primitives":reports
    });
    Ok((packed, report))
}
