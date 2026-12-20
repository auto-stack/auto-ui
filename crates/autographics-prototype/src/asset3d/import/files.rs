//! Resolve local dependencies before handing any bytes to a typed reader.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

const JSON_LIMIT: usize = 4 << 20;
const RAW_LIMIT: usize = 128 << 20;

pub(super) struct Files {
    root: PathBuf,
    source: PathBuf,
    remaining: usize,
    data: BTreeMap<PathBuf, Arc<[u8]>>,
}

fn relative(base: &Path, path: &str) -> Result<PathBuf, String> {
    if path.is_empty()
        || path.len() > 2048
        || path.contains([':', '?', '#'])
        || path.contains(char::is_control)
    {
        return Err("expected a local project-relative path".into());
    }
    let mut result = base.to_owned();
    for part in path.split(['/', '\\']) {
        match part {
            "." => (),
            ".." if result.pop() => (),
            "" | ".." => return Err(format!("absolute path or path outside project: {path}")),
            _ if part.ends_with(['.', ' ']) => return Err("ambiguous path component".into()),
            _ => result.push(part),
        }
    }
    Ok(result)
}

// Decode the URI before checking its components and canonical destination.
fn decode_uri(uri: &str) -> Result<String, String> {
    let mut bytes = uri.bytes();
    let mut decoded = Vec::with_capacity(uri.len());
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let mut digit = || {
                bytes
                    .next()
                    .and_then(|b| (b as char).to_digit(16))
                    .ok_or("invalid percent escape in glTF URI")
            };
            decoded.push((digit()? * 16 + digit()?) as u8);
        } else {
            decoded.push(byte);
        }
    }
    String::from_utf8(decoded).map_err(|_| "glTF URI is not UTF-8".into())
}

fn ext(path: &Path) -> String {
    path.extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub(super) fn number(value: &Value) -> Result<usize, String> {
    value
        .as_u64()
        .and_then(|v| usize::try_from(v).ok())
        .ok_or_else(|| "expected a nonnegative glTF index or length".into())
}

impl Files {
    pub fn new(root: &Path, source: &str) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|e| format!("project root: {e}"))?;
        let source = relative(Path::new(""), source)?;
        if !root.is_dir() || !matches!(ext(&source).as_str(), "glb" | "gltf" | "af9") {
            return Err("expected a project directory and a .glb, .af9 or .gltf file".into());
        }
        Ok(Self {
            root,
            source,
            remaining: RAW_LIMIT,
            data: BTreeMap::new(),
        })
    }

    fn read(&mut self, path: PathBuf) -> Result<Arc<[u8]>, String> {
        if let Some(bytes) = self.data.get(&path) {
            return Ok(bytes.clone());
        }
        if self.data.len() >= 128 {
            return Err("model exceeds 128 source files".into());
        }
        let full = self
            .root
            .join(&path)
            .canonicalize()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if !full.starts_with(&self.root) || !full.is_file() {
            return Err(format!(
                "{} is not a regular file inside the project",
                path.display()
            ));
        }
        let cap = match ext(&path).as_str() {
            "gltf" => self.remaining.min(JSON_LIMIT),
            "agemotion" => self
                .remaining
                .min(crate::asset3d::motion_budget::library::MAX_BYTES),
            _ => self.remaining,
        };
        let mut bytes = Vec::new();
        File::open(full)
            .and_then(|file| file.take(cap as u64 + 1).read_to_end(&mut bytes))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if bytes.len() > cap {
            return Err("model exceeds 128 MiB total, 16 MiB library or 4 MiB JSON".into());
        }
        self.remaining -= bytes.len();
        let bytes: Arc<[u8]> = bytes.into();
        self.data.insert(path, bytes.clone());
        Ok(bytes)
    }

    /// Resolve the pair by stem, never by paths supplied inside a motion file.
    pub(super) fn motion_pair(&mut self) -> Result<(Arc<[u8]>, Arc<[u8]>), String> {
        let model = self.read(self.source.clone())?;
        if self.data.len() != 1 {
            return Err("motion base must contain one embedded BIN".into());
        }
        Ok((model, self.read(self.source.with_extension("agemotion"))?))
    }

    pub fn external(&mut self, uri: &str, extensions: &[&str]) -> Result<Arc<[u8]>, String> {
        let path = relative(
            self.source.parent().unwrap_or(Path::new("")),
            &decode_uri(uri)?,
        )?;
        if !extensions.contains(&ext(&path).as_str()) {
            return Err(format!("expected a local {extensions:?} dependency"));
        }
        self.read(path)
    }

    pub fn identity(&self) -> (String, Vec<String>) {
        let mut hash = Sha256::new();
        hash.update(b"age3d.import.v1");
        let mut dependencies = Vec::with_capacity(self.data.len());
        for (path, bytes) in &self.data {
            let name = path.to_string_lossy().replace('\\', "/");
            hash.update((name.len() as u64).to_le_bytes());
            hash.update(name.as_bytes());
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes.as_ref());
            dependencies.push(name);
        }
        (format!("{:x}", hash.finalize()), dependencies)
    }

    /// Rebase every external view into one aligned buffer. Check against the
    /// original buffer first, before a following file can mask a short span.
    pub fn document(&mut self, template: Option<&str>) -> Result<(Value, Vec<u8>), String> {
        let kind = ext(&self.source);
        let packed = self.read(self.source.clone())?;
        // Preserve original dependencies in the bundle. Only pass decoded,
        // hash-verified bytes through the common GLB admission path.
        let decoded;
        let source = if kind == "af9" {
            let mut base = None;
            if let Some(name) = template {
                let path = relative(Path::new(""), name)?;
                let bytes = self.read(path.clone())?;
                base = Some(match ext(&path).as_str() {
                    "glb" => bytes.to_vec(),
                    "af9" => super::af9::unpack(&bytes, None)?,
                    _ => return Err("AF9 base must be .glb or standalone .af9".into()),
                });
            }
            decoded = super::af9::unpack(&packed, base.as_deref())?;
            decoded.as_slice()
        } else if template.is_some() {
            return Err("base requires an AF9 source".into());
        } else {
            packed.as_ref()
        };
        let (json_bytes, embedded) = if kind != "gltf" {
            if source.len() < 20 || source[8..12] != (source.len() as u32).to_le_bytes() {
                return Err("invalid GLB header length".into());
            }
            let glb = gltf::Glb::from_slice(source).map_err(|e| e.to_string())?;
            (glb.json, glb.bin)
        } else {
            (std::borrow::Cow::Borrowed(source), None)
        };
        if json_bytes.len() > JSON_LIMIT {
            return Err("glTF JSON exceeds 4 MiB".into());
        }
        let mut doc: Value = serde_json::from_slice(&json_bytes).map_err(|e| e.to_string())?;
        if doc["asset"]["version"] != "2.0" {
            return Err("expected glTF 2.0".into());
        }
        if let Some(required) = doc.get("extensionsRequired") {
            for item in required.as_array().ok_or("invalid extensionsRequired")? {
                if item != "KHR_texture_transform" && item != "KHR_materials_emissive_strength" {
                    return Err(format!("unsupported required glTF extension {item}"));
                }
            }
            // Both are interpreted directly from the original material JSON.
            doc.as_object_mut().unwrap().remove("extensionsRequired");
        }
        let buffers = doc["buffers"]
            .as_array()
            .filter(|a| (1..=32).contains(&a.len()))
            .ok_or("expected 1..=32 glTF buffers")?;
        let mut offsets = Vec::with_capacity(buffers.len());
        let mut bin = Vec::new();
        for (i, buffer) in buffers.iter().enumerate() {
            let length = number(&buffer["byteLength"])?;
            let external;
            let bytes = match buffer.get("uri") {
                Some(v) => {
                    external = self.external(v.as_str().ok_or("invalid buffer URI")?, &["bin"])?;
                    external.as_ref()
                }
                None if i == 0 => embedded.as_deref().ok_or("missing embedded GLB buffer")?,
                _ => return Err("expected a local .bin URI".into()),
            };
            if length == 0 || bytes.len().checked_sub(length).is_none_or(|pad| pad > 3) {
                return Err(format!("buffer {i} does not match its declared length"));
            }
            bin.resize(bin.len().next_multiple_of(4), 0);
            if length > RAW_LIMIT.saturating_sub(bin.len()) {
                return Err("expanded buffers exceed 128 MiB".into());
            }
            offsets.push((bin.len(), length));
            bin.extend_from_slice(&bytes[..length]);
        }
        for view in doc["bufferViews"]
            .as_array_mut()
            .ok_or("missing bufferViews")?
        {
            let &(start, total) = offsets
                .get(number(&view["buffer"])?)
                .ok_or("unknown buffer")?;
            let offset = view.get("byteOffset").map_or(Ok(0), number)?;
            let size = number(&view["byteLength"])?;
            if size == 0 || offset.checked_add(size).is_none_or(|end| end > total) {
                return Err("buffer view exceeds its source buffer".into());
            }
            view["buffer"] = json!(0);
            view["byteOffset"] = json!(start + offset);
        }
        doc["buffers"] = json!([{"byteLength":bin.len()}]);
        Ok((doc, bin))
    }
}
