//! Static Auto Object Markup for AGE. Only data passes this boundary. The
//! official Auto parser owns node/array/object syntax, and the existing AGE
//! compiler owns field validation, references, allocation and scene budgets.
mod lex;
mod write;
use auto_atom::AtomParser;
use auto_val::{Kid, Node, Value as Av, ValueKey};
use serde_json::{json, Map, Number, Value};
use std::path::Path;
pub use write::encode;

type Object = Map<String, Value>;
pub const EXTENSIONS: [&str; 4] = ["at", "atom", "json5", "json"];
pub fn is_recipe(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(stem, ext)| stem.ends_with(".age3d") && EXTENSIONS.contains(&ext))
}
pub fn is_config(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| EXTENSIONS.contains(&ext))
}
/// The suffix selects the authoring syntax. The JSON branch keeps strict
/// syntax and duplicate field checks, including for older projects.
pub fn decode(path: &Path, bytes: &[u8]) -> Result<Value, String> {
    if bytes.len() > 2 * 1024 * 1024 {
        return Err("document exceeds 2 MiB".into());
    }
    let input = bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes);
    if matches!(
        path.extension().and_then(|v| v.to_str()),
        Some("at" | "atom" | "json5")
    ) {
        parse(input)
    } else {
        super::recipe::strict_json(input)
    }
}
/// Parse an in-memory Atom document without executing scripts or creating a VM.
pub fn parse(bytes: &[u8]) -> Result<Value, String> {
    if bytes.len() > 2 * 1024 * 1024 {
        return Err("document exceeds 2 MiB".into());
    }
    let src = std::str::from_utf8(bytes)
        .map_err(|e| e.to_string())?
        .trim_start_matches('\u{feff}');
    let (normalized, numbers) = lex::prepare(src)?;
    let tree = AtomParser::parse(&normalized).map_err(|e| format!("Atom: {e}"))?;
    let ctx = Context { numbers: &numbers };
    match tree {
        auto_atom::Atom::Node(n) => {
            let tag = n.name.as_str();
            if !matches!(tag, "world" | "recipe" | "library" | "relay" | "landmarks") {
                return Err(format!("unexpected Atom document node '{tag}'"));
            }
            let body = ctx.body(&n, None)?.1;
            match tag {
                "world" if !body.contains_key("entities") => Err("world requires entities".into()),
                "recipe" if !body.contains_key("root") => Err("recipe requires root".into()),
                _ => Ok(Value::Object(body)),
            }
        }
        auto_atom::Atom::Obj(o) => ctx.value(&Av::obj(o)),
        auto_atom::Atom::Empty => {
            Err("null is not allowed, expected a configuration object".into())
        }
        _ => Err("expected an Atom node or object".into()),
    }
}

/// Locate a single canonical data source in one project directory. Never
/// silently pick an edited file over another equivalent manifest.
pub fn find(dir: &Path, stem: &str) -> Result<std::path::PathBuf, String> {
    let mut paths = EXTENSIONS
        .iter()
        .map(|e| dir.join(format!("{stem}.{e}")))
        .filter(|p| p.is_file());
    let path = paths
        .next()
        .ok_or_else(|| format!("missing {stem} configuration in {}", dir.display()))?;
    if let Some(other) = paths.next() {
        return Err(format!(
            "ambiguous configuration: {} and {}",
            path.display(),
            other.display()
        ));
    }
    Ok(path)
}
struct Context<'a> {
    numbers: &'a [Number],
}
impl Context<'_> {
    fn value(&self, v: &Av) -> Result<Value, String> {
        match v {
            Av::Int(i) => self
                .numbers
                .get(*i as usize)
                .cloned()
                .map(Value::Number)
                .ok_or("invalid number".into()),
            Av::Bool(b) => Ok(Value::Bool(*b)),
            Av::Str(s) => Ok(Value::String(s.as_str().to_owned())),
            Av::Array(a) => a
                .values
                .iter()
                .map(|v| self.value(v))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array),
            Av::Obj(o) => {
                let mut out = Object::new();
                for (k, v) in o.iter() {
                    put(&mut out, key(k)?, self.value(v)?)?;
                }
                Ok(Value::Object(out))
            }
            Av::Nil | Av::Null => Err("null is not allowed, omit optional fields instead".into()),
            Av::Node(n) => Err(format!(
                "use '{}' as a child node, or a plain object as a property",
                n.name
            )),
            _ => Err("expected static Atom data".into()),
        }
    }

    // A node may contribute its name as a dictionary key, an id/name field,
    // or an asset source. Only a single string positional argument is valid.
    fn body(&self, n: &Node, positional: Option<&str>) -> Result<(Option<String>, Object), String> {
        let tag = n.name.as_str();
        let mut obj = Object::new();
        let mut label = None;
        for (k, v) in n.props_iter() {
            let k = key(k)?;
            let value = self.value(v)?;
            if k.is_empty() {
                let field =
                    positional.ok_or_else(|| format!("unexpected positional argument to {tag}"))?;
                if !value.is_string() {
                    return Err(format!("{tag} expects a string or identifier"));
                }
                if field.is_empty() {
                    label = value.as_str().map(String::from);
                } else {
                    put(&mut obj, field, value)?;
                }
            } else {
                put(&mut obj, k, value)?;
            }
        }
        let explicit: std::collections::BTreeSet<_> = obj.keys().cloned().collect();
        for (_, kid) in n.kids_iter() {
            let Kid::Node(child) = kid else {
                return Err("dynamic Atom nodes are not allowed".into());
            };
            let name = child.name.as_str();
            let rule = rules(tag)
                .iter()
                .find(|r| r.name == name)
                .ok_or_else(|| format!("unsupported child '{name}' in '{tag}'"))?;
            let field = rule.field;
            if explicit.contains(field) {
                return Err(format!(
                    "use either '{field}:' or '{name}' children, not both"
                ));
            }
            let pos = match rule.mode {
                Mode::Map => Some(""),
                Mode::List(k) | Mode::One(k) => k,
            };
            let (id, props) = self.body(child, pos)?;
            let entry = Value::Object(props);
            match rule.mode {
                Mode::Map => {
                    let id = id.ok_or_else(|| format!("expected {name}(id)"))?;
                    let table = obj
                        .entry(field)
                        .or_insert_with(|| json!({}))
                        .as_object_mut()
                        .unwrap();
                    put(table, &id, entry)?;
                }
                Mode::List(_) => obj
                    .entry(field)
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .unwrap()
                    .push(entry),
                Mode::One(_) => put(&mut obj, field, entry)?,
            }
        }
        if tag == "entity" {
            if let Some(Value::String(source)) = obj.get("asset") {
                obj.insert("asset".into(), json!({"source":source}));
            }
        }
        Ok((label, obj))
    }
}
fn key(k: &ValueKey) -> Result<&str, String> {
    k.name().ok_or("quote non-string Atom property keys".into())
}
fn put(obj: &mut Object, key: &str, value: Value) -> Result<(), String> {
    if obj.insert(key.to_owned(), value).is_some() {
        return Err(format!("duplicate key '{key}'"));
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Mode {
    Map,
    List(Option<&'static str>),
    One(Option<&'static str>),
}
struct Rule {
    name: &'static str,
    field: &'static str,
    mode: Mode,
}
const fn rule(name: &'static str, field: &'static str, mode: Mode) -> Rule {
    Rule { name, field, mode }
}
const MATERIAL: Rule = rule("material", "materials", Mode::Map);
const MESH: Rule = rule("mesh", "meshes", Mode::Map);
const MODULE: Rule = rule("module", "modules", Mode::Map);
const RIG: Rule = rule("rig", "rigs", Mode::Map);
const SHOT: Rule = rule("shot", "shots", Mode::List(Some("name")));
const ENV: Rule = rule("environment", "environment", Mode::One(None));
const QUALITY: Rule = rule("quality", "quality", Mode::One(None));
const WORLD: &[Rule] = &[
    MATERIAL,
    rule("entity", "entities", Mode::List(Some("id"))),
    ENV,
    QUALITY,
    SHOT,
];
const RECIPE: &[Rule] = &[
    MESH,
    MATERIAL,
    RIG,
    MODULE,
    rule("root", "root", Mode::List(None)),
    ENV,
    QUALITY,
    SHOT,
];
const LIB: &[Rule] = &[MESH, MATERIAL, RIG, MODULE];
const ENTITY: &[Rule] = &[
    rule("asset", "asset", Mode::One(Some("source"))),
    rule("attach", "attach", Mode::One(Some("entity"))),
    rule("retarget", "retarget", Mode::One(Some("source"))),
];
const MODULE_BODY: &[Rule] = &[rule("part", "parts", Mode::List(None))];
const RIG_BODY: &[Rule] = &[
    rule("bone", "bones", Mode::List(Some("name"))),
    rule("clip", "clips", Mode::Map),
];
const CLIP_BODY: &[Rule] = &[rule("track", "tracks", Mode::List(Some("bone")))];
const ENV_BODY: &[Rule] = &[rule("light", "lights", Mode::List(None))];
fn rules(tag: &str) -> &'static [Rule] {
    match tag {
        "world" => WORLD,
        "recipe" => RECIPE,
        "library" => LIB,
        "entity" => ENTITY,
        "module" => MODULE_BODY,
        "rig" => RIG_BODY,
        "clip" => CLIP_BODY,
        "environment" => ENV_BODY,
        _ => &[],
    }
}
