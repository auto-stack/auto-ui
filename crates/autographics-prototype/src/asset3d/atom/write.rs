use super::{rules, Mode, Object, Value};
use std::fmt::Write;

/// Emit static native nodes for the AGE collections and ordinary Atom values
/// for fields such as transforms, PBR factors and animation key arrays.
pub fn encode(value: &Value) -> Result<String, String> {
    let doc = value.as_object().ok_or("expected a document object")?;
    let tag = if doc.contains_key("entities") {
        "world"
    } else if doc.contains_key("root") {
        "recipe"
    } else if doc.contains_key("player") && doc.contains_key("cells") {
        "relay"
    } else {
        "library"
    };
    let mut out = String::new();
    node(&mut out, 0, tag, None, doc)?;
    // A conversion must be lossless including IDs and the order of arrays.
    if super::parse(out.as_bytes())? != *value {
        return Err("Atom round-trip changed the document".into());
    }
    Ok(out)
}

fn key(name: &str) -> String {
    if name
        .as_bytes()
        .first()
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        && !matches!(
            name,
            "true" | "false" | "null" | "nil" | "NaN" | "Infinity" | "inf"
        )
    {
        name.into()
    } else {
        Value::String(name.into()).to_string()
    }
}
fn literal(v: &Value) -> String {
    match v {
        Value::Object(obj) => format!(
            "{{ {} }}",
            obj.iter()
                .map(|(k, v)| format!("{}: {}", key(k), literal(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Array(a) => format!("[{}]", a.iter().map(literal).collect::<Vec<_>>().join(", ")),
        _ => v.to_string(),
    }
}
fn node(
    out: &mut String,
    level: usize,
    tag: &str,
    id: Option<&str>,
    props: &Object,
) -> Result<(), String> {
    let indent = "    ".repeat(level);
    write!(out, "{indent}{tag}").unwrap();
    if let Some(id) = id {
        write!(out, "({})", key(id)).unwrap();
    }
    out.push_str(" {\n");
    let defs = rules(tag);
    for (k, v) in props {
        if defs.iter().any(|r| r.field == k)
            && !v.as_array().is_some_and(Vec::is_empty)
            && !v.as_object().is_some_and(Object::is_empty)
        {
            continue;
        }
        writeln!(out, "{indent}    {}: {}", key(k), literal(v)).unwrap();
    }
    for r in defs {
        let Some(v) = props.get(r.field) else {
            continue;
        };
        if v.as_array().is_some_and(Vec::is_empty) || v.as_object().is_some_and(Object::is_empty) {
            continue;
        }
        let child = |out: &mut String,
                     id: Option<&str>,
                     value: &Value,
                     field: Option<&str>|
         -> Result<(), String> {
            let attrs = value
                .as_object()
                .ok_or_else(|| format!("{} expects object entries", r.field))?;
            if let Some(k) = field {
                if let Some(Value::String(id)) = attrs.get(k) {
                    let mut rest = attrs.clone();
                    rest.remove(k);
                    if tag == "entity" && r.name == "asset" && rest.is_empty() {
                        writeln!(out, "{indent}    asset: {}", Value::String(id.clone())).unwrap();
                        return Ok(());
                    }
                    return node(out, level + 1, r.name, Some(id), &rest);
                }
            }
            node(out, level + 1, r.name, id, attrs)
        };
        match r.mode {
            Mode::Map => {
                for (k, entry) in v
                    .as_object()
                    .ok_or_else(|| format!("expected {} map", r.field))?
                {
                    child(out, Some(k), entry, None)?;
                }
            }
            Mode::List(field) => {
                for entry in v
                    .as_array()
                    .ok_or_else(|| format!("expected {} array", r.field))?
                {
                    child(out, None, entry, field)?;
                }
            }
            Mode::One(field) => child(out, None, v, field)?,
        }
    }
    writeln!(out, "{indent}}}").unwrap();
    Ok(())
}
