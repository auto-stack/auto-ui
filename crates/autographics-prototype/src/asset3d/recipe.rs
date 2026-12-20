//! The versioned input format. Libraries are data-only sibling files.
//! A packed recipe contains only reachable definitions and needs no file access.
use super::{geometry::Geometry, quality::Quality, rig::Rig};
use crate::render3d::{
    Camera3d, ProceduralMaterialPreset, ProceduralPbrSpec, Projection, MAX_INSTANCED_BATCH,
};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{de, Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    io::Read,
    path::Path,
};

pub(super) type Map<T> = BTreeMap<String, T>;
type V = [f32; 3];
type Document = serde_json::Map<String, Value>;
const LIMIT: usize = 2 * 1024 * 1024;
const TABLES: [&str; 4] = ["meshes", "materials", "modules", "rigs"];

pub(super) fn valid_id(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

pub(super) fn read_file(path: &Path, remaining: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(remaining as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() > remaining {
        return Err("recipe and its libraries exceed 2 MiB".into());
    }
    Ok(bytes)
}

// A normal Value would silently overwrite duplicate fields before the typed
// decoders can diagnose them. Reuse serde_json's parser and recursion limit
// while applying the same key and null checks inside every array and object.
struct Strict(Value);

impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: de::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(StrictVisitor).map(Self)
    }
}

struct StrictVisitor;

impl<'de> de::Visitor<'de> for StrictVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a non-null JSON value with unique keys")
    }

    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        Err(E::custom(
            "null is not allowed, omit optional fields instead",
        ))
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Value, E> {
        serde_json::Number::from_f64(v)
            .map(Value::Number)
            .ok_or_else(|| E::custom("expected a finite number"))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut items = Vec::new();
        while let Some(Strict(item)) = seq.next_element()? {
            items.push(item);
        }
        Ok(Value::Array(items))
    }

    fn visit_map<A: de::MapAccess<'de>>(self, mut entries: A) -> Result<Value, A::Error> {
        let mut obj = Document::new();
        while let Some(key) = entries.next_key::<String>()? {
            if obj.contains_key(&key) {
                return Err(de::Error::custom(format!("duplicate key '{key}'")));
            }
            obj.insert(key, entries.next_value::<Strict>()?.0);
        }
        Ok(Value::Object(obj))
    }
}

pub(super) fn strict_json(bytes: &[u8]) -> Result<Value, String> {
    if bytes.len() > LIMIT {
        return Err("recipe exceeds 2 MiB".into());
    }
    let Strict(value) = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    Ok(value)
}

fn checked(value: Value) -> Result<Document, String> {
    let Value::Object(doc) = value else {
        return Err("expected a configuration object".into());
    };
    for key in TABLES {
        let Some(value) = doc.get(key) else { continue };
        let table = value
            .as_object()
            .ok_or_else(|| format!("{key} must be an object"))?;
        if table.len() > 128 {
            return Err(format!("{key} exceeds 128 definitions"));
        }
        if let Some(id) = table.keys().find(|id| !valid_id(id)) {
            return Err(format!("invalid definition '{key}.{id}'"));
        }
    }
    Ok(doc)
}

fn merge(doc: &mut Document, library: Document) -> Result<(), String> {
    for (key, value) in library {
        if !TABLES.contains(&key.as_str()) {
            return Err(format!("unexpected library field '{key}'"));
        }
        let Value::Object(table) = value else {
            return Err(format!("{key} must be an object"));
        };
        if table.is_empty() {
            continue;
        }
        let dst = doc
            .entry(&key)
            .or_insert_with(|| Value::Object(Document::new()))
            .as_object_mut()
            .ok_or_else(|| format!("{key} must be an object"))?;
        for (id, val) in table {
            if dst.contains_key(&id) {
                return Err(format!("duplicate {key}.{id}"));
            }
            if dst.len() >= 128 {
                return Err(format!("{key} exceeds 128 definitions"));
            }
            dst.insert(id, val);
        }
    }
    Ok(())
}

fn document(bytes: &[u8]) -> Result<Document, String> {
    if bytes.len() > LIMIT {
        return Err("recipe exceeds 2 MiB".into());
    }
    // A strict data error (e.g. null or duplicate keys) is already final.
    // Only syntax errors might indicate native Atom or JSON5 source.
    checked(match serde_json::from_slice::<Strict>(bytes) {
        Ok(Strict(value)) => value,
        Err(e) if e.is_data() || e.to_string().contains("recursion limit") => {
            return Err(e.to_string())
        }
        Err(_) => super::atom::parse(bytes)?,
    })
}
fn scene(bytes: &[u8]) -> Result<(Document, Vec<String>), String> {
    let mut doc = document(bytes).map_err(|e| format!("scene: {e}"))?;
    let names = libraries(&mut doc)?;
    Ok((doc, names))
}
fn libraries(doc: &mut Document) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    if let Some(value) = doc.remove("libraries") {
        let Value::Array(list) = value else {
            return Err("libraries must be an array".into());
        };
        if list.len() > 16 {
            return Err("at most 16 libraries".into());
        }
        for item in list {
            let Value::String(name) = item else {
                return Err("expected a sibling library name".into());
            };
            if !super::atom::is_config(&name)
                || name.len() > 128
                || name.starts_with('.')
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
            {
                return Err(format!(
                    "expected a sibling configuration library, got '{name}'"
                ));
            }
            if names.contains(&name) {
                return Err(format!("duplicate library '{name}'"));
            }
            names.push(name);
        }
    }
    Ok(names)
}

pub(super) fn load(path: &Path) -> Result<Value, String> {
    let full = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    load_scoped(full.parent().ok_or("expected a recipe file")?, &full)
}
pub(super) fn load_scoped(root: &Path, path: &Path) -> Result<Value, String> {
    let bytes = read_file(path, LIMIT)?;
    let mut remaining = LIMIT - bytes.len();
    let decode = |p: &Path, b: &[u8]| {
        super::atom::decode(p, b)
            .and_then(checked)
            .map_err(|e| format!("{}: {e}", p.display()))
    };
    let mut doc = decode(path, &bytes)?;
    for name in libraries(&mut doc)? {
        let file = path.with_file_name(&name);
        let real = file.canonicalize().map_err(|e| format!("{name}: {e}"))?;
        if !real.starts_with(root) || !real.is_file() {
            return Err(format!("library outside project: {name}"));
        }
        let bytes = read_file(&file, remaining)?;
        remaining -= bytes.len();
        merge(&mut doc, decode(&file, &bytes)?).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(Value::Object(doc))
}

pub(super) fn parse(bytes: &[u8]) -> Result<Value, String> {
    let (doc, libraries) = scene(bytes)?;
    if !libraries.is_empty() {
        return Err("use CompiledScene::load to resolve libraries before packing".into());
    }
    Ok(Value::Object(doc))
}

fn definitions<T: serde::de::DeserializeOwned>(doc: &Value, key: &str) -> Result<Map<T>, String> {
    let Some(raw) = doc.get(key) else {
        return Ok(Map::new());
    };
    let map = raw
        .as_object()
        .ok_or_else(|| format!("{key} must be a map"))?;
    if map.len() > 128 {
        return Err(format!("{key} exceeds 128 definitions"));
    }
    map.iter()
        .map(|(k, v)| {
            serde_json::from_value(v.clone())
                .map(|value| (k.clone(), value))
                .map_err(|e| format!("{key}.{k}: {e}"))
        })
        .collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Recipe {
    pub version: u32,
    #[serde(default)]
    pub seed: u32,
    #[serde(default = "width")]
    pub width: u32,
    #[serde(default = "height")]
    pub height: u32,
    #[serde(skip)]
    pub meshes: Map<Geometry>,
    #[serde(skip)]
    pub materials: Map<Material>,
    #[serde(skip)]
    pub rigs: Map<Rig>,
    #[serde(skip)]
    pub modules: Map<Module>,
    pub root: Vec<Node>,
    pub shots: Vec<Shot>,
    #[serde(default)]
    pub environment: Environment,
    #[serde(default)]
    pub quality: Quality,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fit {
    template: super::templates::BodyPlan,
    fit: String,
    #[serde(default)]
    landmarks: Map<V>,
    #[serde(default)]
    clips: Map<Value>,
}

impl Recipe {
    pub fn resolve_rigs(
        &mut self,
        doc: &Value,
        ids: &Map<String>,
        models: &Map<crate::assets::ModelData>,
        hints: &Map<super::binding::BindingHints>,
    ) -> Result<Map<String>, String> {
        let mut sources = Map::new();
        let Some(rigs) = doc.get("rigs").and_then(Value::as_object) else {
            return Ok(sources);
        };
        for (name, source) in rigs {
            let resolve = || -> Result<(Rig, Option<String>), String> {
                if source.get("template").is_none() {
                    return Ok((
                        serde_json::from_value(source.clone()).map_err(|e| e.to_string())?,
                        None,
                    ));
                }
                let fit: Fit = serde_json::from_value(source.clone()).map_err(|e| e.to_string())?;
                let id = ids
                    .get(&fit.fit)
                    .ok_or_else(|| format!("fit references missing mesh '{}'", fit.fit))?;
                let positions = &models[id].meshes[0].positions;
                let mut rig = if let Some(info) = hints.get(id).filter(|h| h.plan == fit.template) {
                    info.fit(positions, &fit.landmarks)?
                } else {
                    super::templates::generate(
                        fit.template,
                        super::binding::bounds(positions)?,
                        &fit.landmarks,
                    )?
                };
                if !fit.clips.is_empty() {
                    let mut value = serde_json::to_value(&rig).map_err(|e| e.to_string())?;
                    for (key, clip) in fit.clips {
                        value["clips"][key] = clip;
                    }
                    rig = serde_json::from_value(value).map_err(|e| e.to_string())?;
                }
                Ok((rig, Some(fit.fit)))
            };
            let (rig, fit) = resolve().map_err(|e| format!("rigs.{name}: {e}"))?;
            if let Some(fit) = fit {
                sources.insert(name.clone(), fit);
            }
            self.rigs.insert(name.clone(), rig);
        }
        Ok(sources)
    }

    pub fn decode(doc: &Value) -> Result<Self, String> {
        if doc.get("libraries").is_some() {
            return Err("use CompiledScene::load to resolve libraries before packing".into());
        }
        let mut header = doc.clone();
        for key in TABLES {
            header.as_object_mut().unwrap().remove(key);
        }
        let mut r: Self = serde_json::from_value(header).map_err(|e| format!("scene: {e}"))?;
        if r.version != 1 {
            return Err(format!("unsupported version {}, expected 1", r.version));
        }
        if !(64..=4096).contains(&r.width) || !(64..=4096).contains(&r.height) {
            return Err("width and height must be 64..4096".into());
        }
        if r.root.is_empty() || r.root.len() > 65536 || !(1..=32).contains(&r.shots.len()) {
            return Err("expected 1..65536 root nodes and 1..32 shots".into());
        }
        let mut names = BTreeSet::new();
        for (i, s) in r.shots.iter().enumerate() {
            if !valid_id(&s.name) || !names.insert(s.name.to_ascii_lowercase()) {
                return Err(format!("shots[{i}] has an invalid or duplicate name"));
            }
            s.camera([r.width, r.height])
                .map_err(|e| format!("shots[{i}]: {e}"))?;
            if s.motion {
                let prev = i.checked_sub(1).map(|j| &r.shots[j]);
                if !prev.is_some_and(|p| {
                    p.eye == s.eye && p.target == s.target && p.fov == s.fov && p.time != s.time
                }) {
                    return Err(format!(
                        "shots[{i}]: motion needs the previous camera at a different time"
                    ));
                }
            }
        }
        r.quality.validate()?;
        r.meshes = definitions(doc, "meshes")?;
        r.materials = definitions(doc, "materials")?;
        r.modules = definitions(doc, "modules")?;
        // Manual and fitted rigs are resolved after the source meshes exist.
        Ok(r)
    }
}

fn width() -> u32 {
    1280
}
fn height() -> u32 {
    720
}
fn fov() -> f32 {
    48.0
}
fn ones() -> V {
    [1.; 3]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub name: String,
    pub eye: V,
    pub target: V,
    #[serde(default = "fov")]
    pub fov: f32,
    #[serde(default)]
    pub time: f32,
    #[serde(default)]
    pub motion: bool,
}
impl Shot {
    pub fn camera(&self, [w, h]: [u32; 2]) -> Result<Camera3d, String> {
        let c = Camera3d {
            eye: self.eye.into(),
            target: self.target.into(),
            up: Vec3::Y,
            projection: Projection::Perspective {
                fov_y_deg: self.fov,
                aspect: w as f32 / h as f32,
                near: 0.1,
                far: 200.,
            },
        };
        if !(0.0..=86400.).contains(&self.time)
            || !(10.0..=120.).contains(&self.fov)
            || !c.is_valid()
            || !c.view_proj().is_finite()
        {
            return Err(
                "invalid camera, fov or time (Y-up, eye must not be directly above target)".into(),
            );
        }
        Ok(c)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Module {
    pub rig: Option<String>,
    pub clip: Option<String>,
    pub parts: Vec<Node>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Node {
    pub skin: Option<super::binding::SkinMode>,
    pub mesh: Option<String>,
    pub material: Option<String>,
    pub module: Option<String>,
    pub clip: Option<String>,
    pub bone: Option<String>,
    #[serde(default)]
    position: V,
    #[serde(default)]
    rotation: V,
    #[serde(default = "ones")]
    scale: V,
    #[serde(default)]
    phase: f32,
    pub repeat: Option<Repeat>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Repeat {
    pub count: usize,
    #[serde(default)]
    step: V,
    #[serde(default)]
    turn: f32,
    #[serde(default)]
    jitter: V,
    #[serde(default)]
    yaw: f32,
    #[serde(default)]
    phase: f32,
}

impl Node {
    pub fn validate(&self, r: &Recipe, parent: Option<&Rig>) -> Result<(), String> {
        let bounded = |x: f32| x.abs() <= 100_000.;
        if !self
            .position
            .into_iter()
            .chain(self.rotation)
            .chain([self.phase])
            .all(bounded)
            || !self.scale.into_iter().all(|x| x > 0. && x <= 10_000.)
        {
            return Err("invalid position, rotation, phase or scale".into());
        }
        if let Some(p) = &self.repeat {
            if !(1..=MAX_INSTANCED_BATCH).contains(&p.count)
                || !p.step.into_iter().chain([p.turn, p.phase]).all(bounded)
                || !p
                    .jitter
                    .into_iter()
                    .chain([p.yaw])
                    .all(|x| x >= 0. && bounded(x))
            {
                return Err("invalid repeat count, step, turn, jitter, yaw or phase".into());
            }
        }
        if let Some(bone) = &self.bone {
            if parent.and_then(|rig| rig.bone_index(bone)).is_none() {
                return Err(format!("unresolved bone '{bone}' in enclosing module"));
            }
        }
        if self.skin.is_some() && (parent.is_none() || self.bone.is_some() || self.module.is_some())
        {
            return Err("skin needs a direct mesh part in a rigged module, without bone".into());
        }
        match (&self.mesh, &self.material, &self.module) {
            (Some(g), Some(m), None) => {
                if !r.meshes.contains_key(g) {
                    return Err(format!("unknown mesh '{g}'"));
                }
                if !r.materials.contains_key(m) {
                    return Err(format!("unknown material '{m}'"));
                }
                if self.clip.is_some()
                    || self.phase != 0.
                    || self.repeat.as_ref().is_some_and(|p| p.phase != 0.)
                {
                    return Err("clip and phase belong on module nodes".into());
                }
            }
            (None, None, Some(name)) => {
                let module = r
                    .modules
                    .get(name)
                    .ok_or_else(|| format!("unknown module '{name}'"))?;
                if let Some(c) = &self.clip {
                    let rig = module
                        .rig
                        .as_ref()
                        .and_then(|n| r.rigs.get(n))
                        .ok_or("clip override needs a rig on the referenced module")?;
                    rig.check_clip(c)?;
                }
            }
            _ => return Err("expected either mesh + material or module".into()),
        }
        Ok(())
    }
    pub fn local(&self, index: usize, random: &mut impl FnMut() -> f32) -> (Mat4, f32) {
        let mut p = Vec3::from_array(self.position);
        let [x, mut y, z] = self.rotation;
        let mut phase = self.phase;
        if let Some(r) = &self.repeat {
            let i = index as f32;
            p += Vec3::from_array(r.step) * i;
            p += Vec3::from_array(r.jitter.map(|v| v * random()));
            y += r.turn * i + r.yaw * random();
            phase += i * r.phase;
        }
        let q = Quat::from_euler(
            EulerRot::XYZ,
            x.to_radians(),
            y.to_radians(),
            z.to_radians(),
        );
        (
            Mat4::from_scale_rotation_translation(self.scale.into(), q, p),
            phase,
        )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Material {
    pub preset: Option<String>,
    pub size: Option<u32>,
    pub seed: Option<u32>,
    pub tint: Option<V>,
    pub bump: Option<f32>,
    pub wear: Option<f32>,
    #[serde(default = "ones")]
    pub color: V,
    #[serde(default)]
    pub emission: V,
    pub metallic: Option<f32>,
    pub roughness: Option<f32>,
    pub normal_scale: Option<f32>,
    pub uv: Option<[f32; 2]>,
    pub triplanar: Option<f32>,
    #[serde(default)]
    pub wet: bool,
}

impl Material {
    pub(super) fn item(&self) -> Result<crate::render3d::InstancedLitItem, String> {
        let [red, green, blue] = self.color;
        let triplanar = self.triplanar.unwrap_or(0.);
        if triplanar > 0. && self.uv.is_some() {
            return Err("choose uv or triplanar".into());
        }
        let mapped = self.preset.is_some();
        crate::render3d::InstancedLitItem::admit(
            Mat4::IDENTITY,
            [red, green, blue, 1.],
            self.metallic.unwrap_or(if mapped { 1. } else { 0. }),
            self.roughness.unwrap_or(if mapped { 1. } else { 0.55 }),
            self.emission,
        )
        .and_then(|i| i.with_normal_scale(self.normal_scale.unwrap_or(1.)))
        .and_then(|i| i.with_uv_scale(self.uv.unwrap_or([1.; 2])))
        .and_then(|i| i.with_triplanar_scale(triplanar))
        .map_err(|e| e.to_string())
    }
    pub fn bake(&self, seed: u32) -> Result<Option<ProceduralPbrSpec>, String> {
        if !self.color.iter().all(|v| (0.0..=4.).contains(v))
            || !self.emission.iter().all(|v| (0.0..=32.).contains(v))
        {
            return Err("color must be 0..4, emission 0..32".into());
        }
        let Some(name) = &self.preset else {
            if self.size.is_some()
                || self.seed.is_some()
                || self.tint.is_some()
                || self.bump.is_some()
                || self.wear.is_some()
            {
                return Err("bake parameters require a preset".into());
            }
            return Ok(None);
        };
        let preset = ProceduralMaterialPreset::all()
            .iter()
            .find(|p| p.name() == name)
            .ok_or_else(|| format!("unknown PBR preset '{name}'"))?;
        // Keep the float seed in a range where the shader's noise functions retain precision.
        let s = self.seed.unwrap_or(seed).wrapping_mul(2654435761);
        ProceduralPbrSpec::admit(
            *preset,
            self.size.unwrap_or(256),
            (s >> 8) as f32 / 65536.,
            self.bump.unwrap_or(1.2),
            self.wear.unwrap_or(0.35),
            self.tint.unwrap_or([1.; 3]),
        )
        .map(Some)
        .map_err(|e| e.to_string())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Light {
    pub position: V,
    pub color: V,
    pub energy: f32,
    pub distance: f32,
}
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Environment {
    pub sun: V,
    pub sun_color: V,
    pub sun_energy: f32,
    pub fog: V,
    pub density: f32,
    pub clouds: f32,
    pub exposure: f32,
    pub shadow_size: u32,
    pub shadow_radius: f32,
    pub shadow_center: V,
    pub wet_y: f32,
    pub wet_strength: f32,
    pub lights: Vec<Light>,
}
impl Default for Environment {
    fn default() -> Self {
        Self {
            sun: [0.5, 0.8, 0.35],
            sun_color: [1., 0.89, 0.72],
            sun_energy: 2.4,
            fog: [0.40, 0.53, 0.67],
            density: 0.012,
            clouds: 0.28,
            exposure: 1.,
            shadow_size: 2048,
            shadow_radius: 18.,
            shadow_center: [0., 1., 0.],
            wet_y: 0.,
            wet_strength: 0.,
            lights: Vec::new(),
        }
    }
}

#[cfg(test)]
mod strict_json_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rejects_duplicate_keys_at_every_level_including_escaped_names_and_clips() {
        for input in [
            r#"{"width":1,"wi\u0064th":2}"#,
            r#"{"meshes":{"panel":{},"panel":{}}}"#,
            r#"{"materials":{"a":{"wet":true,"wet":false}}}"#,
            r#"{"modules":{"a":{"parts":[{"mesh":"a","mesh":"b"}]}}}"#,
            r#"{"rigs":{"a":{"clips":{"walk":{},"walk":{}}}}}"#,
        ] {
            assert!(
                parse(input.as_bytes()).unwrap_err().contains("duplicate"),
                "{input}"
            );
        }
    }

    #[test]
    fn preserves_json_types_and_rejects_explicit_nulls() {
        let input = br#"{"seed":18446744073709551615,"root":[-7,0.25,false,["x",true]]}"#;
        let doc = parse(input).unwrap();
        assert_eq!(doc["seed"].as_u64(), Some(u64::MAX));
        assert_eq!(doc["root"], json!([-7, 0.25, false, ["x", true]]));
        for input in [
            "null",
            r#"{"root":[null]}"#,
            r#"{"materials":{"a":{"tint":null}}}"#,
        ] {
            assert!(parse(input.as_bytes()).unwrap_err().contains("null"));
        }
        assert!(parse(b"{} {}").is_err());
    }

    #[test]
    fn accepts_only_bounded_lists_of_distinct_sibling_libraries_in_file_mode() {
        assert_eq!(parse(br#"{"libraries":[]}"#).unwrap(), json!({}));
        let file = br#"{"libraries":["props.json"]}"#;
        assert!(parse(file).unwrap_err().contains("CompiledScene::load"));
        assert_eq!(scene(file).unwrap().1, ["props.json"]);
        for list in [
            json!(["../props.json"]),
            json!(["props.json", "props.json"]),
            json!([".hidden.json"]),
            json!(["props.png"]),
            json!([1]),
        ] {
            assert!(scene(json!({"libraries":list}).to_string().as_bytes()).is_err());
        }
        let mut files: Vec<_> = (0..16).map(|i| format!("p{i}.json")).collect();
        assert!(scene(json!({"libraries":files}).to_string().as_bytes()).is_ok());
        files.push("more.json".into());
        assert!(scene(json!({"libraries":files}).to_string().as_bytes()).is_err());
    }

    #[test]
    fn library_merge_limits_fields_ids_and_combined_table_size() {
        for input in [r#"{"root":[]}"#, r#"{"version":1}"#, r#"{"libraries":[]}"#] {
            let library = document(input.as_bytes()).unwrap();
            assert!(merge(&mut Document::new(), library).is_err());
        }
        for key in TABLES {
            let table = |n| {
                let defs: Document = (0..n).map(|i| (format!("a-{i}"), json!({}))).collect();
                json!({(key):defs}).to_string()
            };
            assert!(document(json!({(key):{"bad id":{}}}).to_string().as_bytes()).is_err());
            assert!(document(table(129).as_bytes()).is_err());
            let mut doc = document(table(127).as_bytes()).unwrap();
            let duplicate = document(table(1).as_bytes()).unwrap();
            assert!(merge(&mut doc, duplicate)
                .unwrap_err()
                .contains("duplicate"));
            let one = document(json!({(key):{"one":{}}}).to_string().as_bytes()).unwrap();
            merge(&mut doc, one).unwrap();
            let two = document(json!({(key):{"two":{}}}).to_string().as_bytes()).unwrap();
            assert!(merge(&mut doc, two).unwrap_err().contains("128"));
        }
    }

    #[test]
    fn retains_byte_and_recursion_budgets() {
        let mut bytes = b"{}".to_vec();
        bytes.resize(LIMIT, b' ');
        assert!(parse(&bytes).is_ok());
        bytes.push(b' ');
        assert!(parse(&bytes).unwrap_err().contains("2 MiB"));
        let deep = format!(r#"{{"root":{}0{}}}"#, "[".repeat(128), "]".repeat(128));
        assert!(parse(deep.as_bytes())
            .unwrap_err()
            .contains("recursion limit"));
    }
}
