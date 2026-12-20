use super::{atlas::Chart, glb, Piece, Polygon, NONE};
use glam::{DVec2, DVec3};
use gltf::{accessor::DataType, Accessor};
use serde_json::{json, Value};
use std::{collections::HashMap, io::Write};

// One original row, an edge midpoint or a triangular face centroid.
// Sorted indices give both sides of a shared edge identical interpolation.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Sample([u32; 3]);
impl Sample {
    fn corner(i: u32) -> Self {
        Self([i, NONE, NONE])
    }
    fn edge(a: u32, b: u32) -> Self {
        Self([a.min(b), a.max(b), NONE])
    }
    fn ids(&self) -> &[u32] {
        let n = if self.0[1] == NONE {
            1
        } else if self.0[2] == NONE {
            2
        } else {
            3
        };
        &self.0[..n]
    }
    fn mean(self, p: &[DVec3]) -> DVec3 {
        self.ids().iter().map(|&i| p[i as usize]).sum::<DVec3>() / self.ids().len() as f64
    }
}

fn split(poly: Polygon, all: bool, mut emit: impl FnMut(&[Sample])) {
    let [a, b, c, d] = poly.0;
    if !all {
        emit(&poly.0.map(Sample::corner)[..poly.ids().len()]);
        return;
    }
    // A paired quad's center lies on its original diagonal. This preserves
    // both original planes and their piecewise-linear texture coordinates.
    let center = if d == NONE {
        Sample([a, b, c])
    } else {
        Sample::edge(a, c)
    };
    let ids = poly.ids();
    for (i, &v) in ids.iter().enumerate() {
        let next = ids[(i + 1) % ids.len()];
        let prev = ids[(i + ids.len() - 1) % ids.len()];
        emit(&[
            Sample::corner(v),
            Sample::edge(v, next),
            center,
            Sample::edge(prev, v),
        ]);
    }
}

#[derive(Default)]
struct Layout {
    samples: Vec<Sample>,
    uv: Vec<[f32; 2]>,
    polys: Vec<Polygon>,
    triangles: Vec<u32>,
}
impl Layout {
    fn new(piece: &Piece, charts: &[Chart], split_all: bool) -> Self {
        let mut layout = Self::default();
        let mut map = HashMap::new();
        for chart in charts {
            map.clear();
            for &f in &chart.faces {
                split(piece.polygons[f], split_all, |vertices| {
                    let mut ids = [NONE; 4];
                    for (i, &s) in vertices.iter().enumerate() {
                        ids[i] = *map.entry(s).or_insert_with(|| {
                            let id = layout.samples.len() as u32;
                            layout.samples.push(s);
                            layout.uv.push(chart.uv(s.mean(&piece.points)));
                            id
                        });
                    }
                    layout.polys.push(Polygon(ids));
                    layout.triangles.extend_from_slice(&ids[..3]);
                    if ids[3] != NONE {
                        layout.triangles.extend([ids[0], ids[2], ids[3]]);
                    }
                });
            }
        }
        layout
    }

    fn validate(&self, points: &[[f32; 3]]) -> Result<(), String> {
        if self.uv.iter().flatten().any(|v| !(0.0..=1.0).contains(v)) {
            return Err("atlas UV outside the unit square".into());
        }
        for (i, t) in self.triangles.chunks_exact(3).enumerate() {
            let ids = [t[0], t[1], t[2]];
            let [a, b, c] = ids.map(|j| DVec2::from_array(self.uv[j as usize].map(f64::from)));
            let [p, q, r] = ids.map(|j| DVec3::from_array(points[j as usize].map(f64::from)));
            if (b - a).perp_dot(c - a) <= 0. || (q - p).cross(r - p) == DVec3::ZERO {
                return Err(format!(
                    "face {i} lost precision at f32, remove slivers or split the asset"
                ));
            }
        }
        Ok(())
    }
}

fn floats<const N: usize>(
    out: &mut glb::Packed,
    data: &[[f32; N]],
    bounds: bool,
) -> Result<usize, String> {
    let view = out.view(data.len() * N * 4, Some(34962))?;
    for v in data.iter().flatten() {
        out.bin.extend_from_slice(&v.to_le_bytes());
    }
    let mut a =
        json!({"bufferView":view,"componentType":5126,"type":format!("VEC{N}"),"count":data.len()});
    if bounds {
        let (mut lo, mut hi) = (data[0], data[0]);
        for v in data {
            for k in 0..N {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        a["min"] = json!(&lo[..]);
        a["max"] = json!(&hi[..]);
    }
    out.accessors.push(a);
    Ok(out.accessors.len() - 1)
}

fn rows(
    out: &mut glb::Packed,
    attr: &Accessor<'_>,
    name: &str,
    bin: &[u8],
    samples: &[Sample],
) -> Result<usize, String> {
    let source = glb::rows(attr, bin)?;
    let stride = attr.size().next_multiple_of(4);
    let view = out.view(samples.len() * stride, Some(34962))?;
    if stride != attr.size() {
        out.views[view]["byteStride"] = json!(stride);
    }
    let (size, component) = match attr.data_type() {
        DataType::F32 => (4, 5126),
        DataType::U16 => (2, 5123),
        DataType::U8 => (1, 5121),
        _ => return Err(format!("cannot interpolate {name}")),
    };
    let dim = attr.size() / size;
    if !(2..=4).contains(&dim) {
        return Err(format!("unsupported {name} layout"));
    }
    for s in samples {
        let rows = s.ids();
        if rows.len() == 1 {
            out.bin.extend_from_slice(source.row(rows[0] as usize));
        } else {
            let mut values = [0f64; 4];
            for &i in rows {
                for (j, bytes) in source.row(i as usize).chunks_exact(size).enumerate() {
                    values[j] += match size {
                        1 => bytes[0] as f64,
                        2 => u16::from_le_bytes([bytes[0], bytes[1]]) as f64,
                        _ => f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f64,
                    };
                }
            }
            values.iter_mut().for_each(|x| *x /= rows.len() as f64);
            if name == "TANGENT" {
                if values[3].abs() != 1. {
                    return Err("split tangent handedness seams before subdivision".into());
                }
                let v = DVec3::new(values[0], values[1], values[2])
                    .try_normalize()
                    .ok_or("opposing tangents")?;
                values[..3].copy_from_slice(&v.to_array());
            }
            for &v in &values[..dim] {
                match size {
                    1 => out.bin.push(v.round() as u8),
                    2 => out.bin.extend_from_slice(&(v.round() as u16).to_le_bytes()),
                    _ => out.bin.extend_from_slice(&(v as f32).to_le_bytes()),
                }
            }
        }
        out.bin.resize(out.bin.len() + stride - attr.size(), 0);
    }
    let mut a = json!({"bufferView":view,"type":format!("VEC{dim}"),"count":samples.len(),"componentType":component});
    if attr.normalized() {
        a["normalized"] = json!(true);
    }
    out.accessors.push(a);
    Ok(out.accessors.len() - 1)
}

fn normals(
    piece: &Piece,
    source: Option<&Accessor<'_>>,
    bin: &[u8],
    samples: &[Sample],
) -> Result<Vec<[f32; 3]>, String> {
    let mut n = vec![DVec3::ZERO; piece.points.len()];
    if let Some(a) = source {
        let data = glb::rows(a, bin)?;
        for (i, item) in n.iter_mut().enumerate() {
            let row = data.row(i);
            *item = DVec3::from_array(std::array::from_fn(|k| {
                let start = k * 4;
                f32::from_le_bytes(row[start..start + 4].try_into().unwrap()) as f64
            }));
        }
    } else {
        // Smooth before splitting the UV seam, so the cut does not introduce
        // a hard shading edge on models without authored normals.
        for face in &piece.polygons {
            let [a, b, c, d] = face.0;
            for ids in [[a, b, c], [a, c, d]] {
                if ids[2] == NONE {
                    continue;
                }
                let [p, q, r] = ids.map(|i| piece.points[i as usize]);
                let v = (q - p).cross(r - p);
                for i in ids {
                    n[i as usize] += v;
                }
            }
        }
        for v in &mut n {
            *v = v.normalize_or_zero();
        }
    }
    samples
        .iter()
        .map(|&s| {
            let v = s.mean(&n);
            if source.is_some() && s.ids().len() == 1 {
                return Ok(v.as_vec3().to_array());
            }
            v.try_normalize()
                .map(|x| x.as_vec3().to_array())
                .ok_or_else(|| "cannot interpolate opposing or zero normals".into())
        })
        .collect()
}

// Refuse missing source UVs rather than letting the new atlas accidentally
// become the coordinates for an existing texture.
fn check_material(raw: &Value, p: &Value) -> Result<(), String> {
    let Some(material) = p["material"].as_u64() else {
        return Ok(());
    };
    let m = &raw["materials"][material as usize];
    let pbr = &m["pbrMetallicRoughness"];
    for info in [
        &pbr["baseColorTexture"],
        &pbr["metallicRoughnessTexture"],
        &m["normalTexture"],
        &m["occlusionTexture"],
        &m["emissiveTexture"],
    ] {
        if info.is_null() {
            continue;
        }
        let set = info["extensions"]["KHR_texture_transform"]["texCoord"]
            .as_u64()
            .or_else(|| info["texCoord"].as_u64())
            .unwrap_or(0);
        if p["attributes"].get(format!("TEXCOORD_{set}")).is_none() {
            return Err(format!("existing texture requires missing TEXCOORD_{set}"));
        }
    }
    Ok(())
}

pub(super) struct Export {
    set: u32,
    subdivide: bool,
    positions: usize,
    pub vertices: usize,
    pub obj: Vec<u8>,
}

impl Export {
    pub fn new(set: u32, subdivide: bool) -> Self {
        Self {
            set,
            subdivide,
            positions: 0,
            vertices: 0,
            obj: b"# AGE mesh-local geometry and generated UV atlas\n".to_vec(),
        }
    }
    pub fn write(
        &mut self,
        piece: &Piece,
        charts: &[Chart],
        accessors: &[Accessor<'_>],
        bin: &[u8],
        raw: &mut Value,
        out: &mut glb::Packed,
    ) -> Result<(), String> {
        let layout = Layout::new(piece, charts, self.subdivide);
        if self.vertices + layout.samples.len() > 1_000_000 {
            return Err("UV cuts exceed one million vertices".into());
        }
        let positions = layout
            .samples
            .iter()
            .map(|&v| v.mean(&piece.points).as_vec3().to_array())
            .collect::<Vec<_>>();
        layout.validate(&positions)?;
        let old = &raw["meshes"][piece.mesh]["primitives"][piece.primitive];
        check_material(raw, old)?;
        let base = old["attributes"]["NORMAL"]
            .as_u64()
            .and_then(|i| accessors.get(i as usize));
        let n = normals(piece, base, bin, &layout.samples)?;
        let primitive = &mut raw["meshes"][piece.mesh]["primitives"][piece.primitive];
        let attrs = primitive["attributes"]
            .as_object_mut()
            .ok_or("missing attributes")?;
        for (name, id) in attrs.iter_mut() {
            if name == "POSITION" || name == "NORMAL" {
                continue;
            }
            let a = accessors
                .get(id.as_u64().ok_or("invalid accessor id")? as usize)
                .ok_or("invalid accessor")?;
            *id = json!(rows(out, a, name, bin, &layout.samples)?);
        }
        attrs.insert("POSITION".into(), json!(floats(out, &positions, true)?));
        attrs.insert("NORMAL".into(), json!(floats(out, &n, false)?));
        attrs.insert(
            format!("TEXCOORD_{}", self.set),
            json!(floats(out, &layout.uv, false)?),
        );
        primitive["indices"] = json!(out.triangles(positions.len(), &layout.triangles)?);
        self.write_obj(piece, &layout, &positions, &n)?;
        self.vertices += layout.samples.len();
        Ok(())
    }

    fn write_obj(
        &mut self,
        piece: &Piece,
        layout: &Layout,
        positions: &[[f32; 3]],
        normals: &[[f32; 3]],
    ) -> Result<(), String> {
        let mut unique = HashMap::new();
        let mut original = Vec::with_capacity(positions.len());
        let bytes = &mut self.obj;
        writeln!(bytes, "g mesh_{}_primitive_{}", piece.mesh, piece.primitive).unwrap();
        for (i, &s) in layout.samples.iter().enumerate() {
            let v = *unique.entry(s).or_insert_with(|| {
                let [x, y, z] = positions[i];
                writeln!(bytes, "v {x} {y} {z}").unwrap();
                self.positions += 1;
                self.positions
            });
            original.push(v);
            let [u, v] = layout.uv[i];
            let [x, y, z] = normals[i];
            writeln!(bytes, "vt {u} {v}\nvn {x} {y} {z}").unwrap();
            if bytes.len() > 128 << 20 {
                return Err("OBJ exceeds 128 MiB".into());
            }
        }
        for face in &layout.polys {
            bytes.push(b'f');
            for &i in face.ids() {
                let index = self.vertices + i as usize + 1;
                write!(bytes, " {}/{index}/{index}", original[i as usize]).unwrap();
            }
            bytes.push(b'\n');
            if bytes.len() > 128 << 20 {
                return Err("OBJ exceeds 128 MiB".into());
            }
        }
        Ok(())
    }
}
