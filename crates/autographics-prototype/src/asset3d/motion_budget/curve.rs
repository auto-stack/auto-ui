//! Read the original data directly, without admitting it to the runtime or
//! allocating a vector per vertex/key. Shared and strided accessors are legal.
use super::{index, list, MAX_MORPH_TARGETS};
use glam::Quat;
use serde_json::Value;

type Row = [f32; MAX_MORPH_TARGETS];
const REST_EPS: f32 = 1e-6;
const KEY_EPS: f32 = 1e-5;

pub(super) struct Stream<'a> {
    bytes: &'a [u8],
    stride: usize,
    pub count: usize,
    pub width: usize,
}

impl<'a> Stream<'a> {
    pub fn read(doc: &Value, bin: &'a [u8], id: usize) -> Result<Self, String> {
        let a = &doc["accessors"][id];
        let width = match a["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            _ => return Err(format!("accessor {id}: expected SCALAR, VEC3 or VEC4")),
        };
        if a["componentType"] != 5126
            || a.get("sparse").is_some()
            || a.get("normalized").is_some_and(|v| v != false)
        {
            return Err(format!("accessor {id}: expected dense floats"));
        }
        let view = &doc["bufferViews"][index(&a["bufferView"])?];
        let start = view.get("byteOffset").map(index).transpose()?.unwrap_or(0);
        let len = index(&view["byteLength"])?;
        let offset = a.get("byteOffset").map(index).transpose()?.unwrap_or(0);
        let stride = view
            .get("byteStride")
            .map(index)
            .transpose()?
            .unwrap_or(width * 4);
        let count = index(&a["count"])?;
        let end = count
            .checked_sub(1)
            .and_then(|n| n.checked_mul(stride))
            .and_then(|v| v.checked_add(width * 4))
            .and_then(|v| v.checked_add(offset));
        if view["buffer"] != 0
            || start % 4 != 0
            || offset % 4 != 0
            || stride % 4 != 0
            || !(width * 4..=252).contains(&stride)
            || end.is_none_or(|v| v > len)
            || start.checked_add(len).is_none_or(|v| v > bin.len())
        {
            return Err(format!("accessor {id}: invalid animation span or stride"));
        }
        Ok(Self {
            bytes: &bin[start + offset..start + len],
            stride,
            count,
            width,
        })
    }

    pub fn bytes(&self, i: usize) -> &[u8] {
        &self.bytes[i * self.stride..i * self.stride + self.width * 4]
    }

    fn scalar(&self, i: usize) -> f32 {
        let start = i / self.width * self.stride + i % self.width * 4;
        f32::from_le_bytes(self.bytes[start..start + 4].try_into().unwrap())
    }
}

pub(super) struct Curve<'a> {
    input: Stream<'a>,
    output: Stream<'a>,
    width: usize,
    rotation: bool,
    step: bool,
    pub constant: bool,
    pub rest: bool,
}

fn quat(v: Row) -> Quat {
    Quat::from_xyzw(v[0], v[1], v[2], v[3])
}

fn matches(a: Row, b: Row, rotation: bool, eps: f32) -> bool {
    if rotation {
        let (a, b) = (quat(a).normalize(), quat(b).normalize());
        (a - b).length_squared().min((a + b).length_squared()) <= eps * eps
    } else {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() <= eps)
    }
}

impl<'a> Curve<'a> {
    pub fn read(
        doc: &Value,
        bin: &'a [u8],
        target: &Value,
        sampler: &Value,
    ) -> Result<Self, String> {
        let node = list(doc, "nodes")?
            .get(index(&target["node"])?)
            .ok_or("unknown target node")?;
        let input = Stream::read(doc, bin, index(&sampler["input"])?)?;
        let output = Stream::read(doc, bin, index(&sampler["output"])?)?;
        let step = match sampler.get("interpolation") {
            None => false,
            Some(v) if v == "LINEAR" => false,
            Some(v) if v == "STEP" => true,
            Some(v) => return Err(format!("unsupported interpolation {v}")),
        };
        let path = target["path"].as_str().ok_or("missing target path")?;
        let rotation = path == "rotation";
        let mut base = [0.; MAX_MORPH_TARGETS];
        let mut rest = node.get(path);
        let width = match path {
            "translation" => 3,
            "scale" => {
                base[..3].fill(1.);
                3
            }
            "rotation" => {
                base[3] = 1.;
                4
            }
            "weights" => {
                let mesh = &doc["meshes"][index(&node["mesh"])?];
                rest = rest.or_else(|| mesh.get("weights"));
                list(&mesh["primitives"][0], "targets")?.len()
            }
            _ => return Err(format!("unsupported path {path}")),
        };
        if path != "weights" && node.get("matrix").is_some() {
            return Err("animated matrix node".into());
        }
        if input.width != 1
            || !(1..=MAX_MORPH_TARGETS).contains(&width)
            || output.width != if path == "weights" { 1 } else { width }
            || input.count * width != output.count * output.width
        {
            return Err("invalid key/output dimensions".into());
        }
        if let Some(rest) = rest {
            let values = rest
                .as_array()
                .filter(|v| v.len() == width)
                .ok_or("invalid rest vector")?;
            for (dst, v) in base.iter_mut().zip(values) {
                *dst = v.as_f64().ok_or("invalid rest component")? as f32;
            }
        }
        if base.iter().any(|v| !v.is_finite())
            || (rotation && (quat(base).length_squared() - 1.).abs() > 1e-4)
            || (path == "scale" && base[..3].iter().any(|x| *x <= 0.))
        {
            return Err("invalid rest pose".into());
        }
        let mut track = Self {
            input,
            output,
            width,
            rotation,
            step,
            constant: true,
            rest: true,
        };
        let first = track.row(0);
        let mut prev = -1.;
        for i in 0..track.len() {
            let t = track.time(i);
            let v = track.row(i);
            if !t.is_finite()
                || t < 0.
                || t <= prev
                || v.iter().any(|x| !x.is_finite())
                || (rotation && (quat(v).length_squared() - 1.).abs() > 1e-4)
                || (path == "scale" && v[..3].iter().any(|x| *x <= 0.))
            {
                return Err(format!("invalid time or value at key {i}"));
            }
            prev = t;
            track.constant &= matches(v, first, rotation, 0.);
            track.rest &= matches(v, base, rotation, if step { 0. } else { REST_EPS });
        }
        // Tiny baked jitter around rest is common. A deliberately keyed
        // constant that differs from rest is not jitter, however small.
        if track.constant {
            track.rest = matches(first, base, rotation, 0.);
        }
        Ok(track)
    }

    pub fn len(&self) -> usize {
        self.input.count
    }
    pub fn time(&self, i: usize) -> f32 {
        self.input.scalar(i)
    }

    fn row(&self, i: usize) -> Row {
        let mut v = [0.; MAX_MORPH_TARGETS];
        for (k, x) in v.iter_mut().take(self.width).enumerate() {
            *x = self.output.scalar(i * self.width + k);
        }
        v
    }

    // Test each original knot against the same local interpolation used in AGE.
    // Bisection bounds the worst case to O(n log n), even for noisy baked tracks.
    fn reduce(&self, start: usize, end: usize, keys: &mut Vec<usize>) {
        if end <= start + 1 {
            return;
        }
        let (a, b) = (self.row(start), self.row(end));
        let (t0, t1) = (self.time(start), self.time(end));
        for i in start + 1..end {
            let t = (self.time(i) - t0) / (t1 - t0);
            let mut v = [0.; MAX_MORPH_TARGETS];
            if self.rotation {
                let q = quat(a)
                    .normalize()
                    .slerp(quat(b).normalize(), t)
                    .normalize();
                v[..4].copy_from_slice(&q.to_array());
            } else {
                for k in 0..self.width {
                    v[k] = a[k] * (1. - t) + b[k] * t;
                }
            }
            if !matches(v, self.row(i), self.rotation, KEY_EPS) {
                let mid = start + (end - start) / 2;
                self.reduce(start, mid, keys);
                keys.push(mid);
                self.reduce(mid, end, keys);
                break;
            }
        }
    }

    pub fn retained(&self) -> Vec<usize> {
        let end = self.len() - 1;
        let mut keys = vec![0];
        if self.step {
            for i in 1..end {
                if !matches(self.row(i - 1), self.row(i), self.rotation, 0.) {
                    keys.push(i);
                }
            }
        } else if !self.constant {
            self.reduce(0, end, &mut keys);
        }
        if end != 0 {
            keys.push(end);
        }
        keys
    }
}
