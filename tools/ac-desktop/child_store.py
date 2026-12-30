"""Forward typed child Store messages to the owning AC root."""
import re

KINDS = {"String": "str", "i32": "int", "bool": "bool", "f32": "float"}


# Large Stores can have hundreds of fields and multiple projection sites.
# Share checked conversions, including destruction of the old field, by type.
SETTERS = {
    "Vec<serde_json::Value>": ("list", 'match value { serde_json::Value::Array(v) => v, _ => panic!("bad AC list") }'),
    "String": ("text", 'match value { serde_json::Value::String(v) => v, _ => panic!("bad AC text") }'),
    "i32": ("int", 'value.as_i64().and_then(|v| i32::try_from(v).ok()).expect("bad AC int")'),
    "i64": ("wide", 'value.as_i64().expect("bad AC i64")'),
    "bool": ("bool", 'value.as_bool().expect("bad AC bool")'),
}


def setters(types):
    return "".join(
        f"#[inline(never)]\nfn __ac_set_{name}(slot: &mut {ty}, value: serde_json::Value) {{ *slot = {expr}; }}\n"
        for ty, (name, expr) in SETTERS.items() if ty in types)


def assign(path, ty):
    if ty in SETTERS:
        return f"__ac_set_{SETTERS[ty][0]}(&mut self.{path}, value);"
    return f'self.{path} = serde_json::from_value(value).expect("bad {path}");'


def child_bridge(store, host, remaining, handlers, fields, *, required_events=None,
                 aliases=("store",), root_alias="store", qualified=False):
    msg = store + "Msg"
    # Retain only constructors that native children call. All other message
    # handlers are internal to AC and need no Rust stand-in.
    alias = "(?:" + "|".join(map(re.escape, sorted(aliases))) + ")"
    refs = re.findall(rf"\bself\.{alias}\.on\({msg}::(\w+)", remaining)
    if len(refs) != len(re.findall(rf"\b{re.escape(msg)}\b", remaining)):
        raise ValueError(f"unresolved child reference to {msg}")
    if not refs:
        return "", "", ""
    if re.search(rf"\.{alias}\.\w+\s*=(?!=)", remaining):
        raise ValueError("child writes directly to a projected Store")
    enum = host.split(f"pub enum {msg} {{", 1)[1].split("\n}", 1)[0]
    declarations, arms = [], []
    for key in sorted(set(refs)):
        variants = re.findall(rf"^    {key}(?:\(([^()]*)\))?,$", enum, re.M)
        if len(variants) != 1:
            raise ValueError(f"missing or ambiguous {msg}::{key}")
        payload = variants[0].split(", ") if variants[0] else []
        event = f"St_{store}_{key}" if qualified else "St_" + key
        handler = handlers.get(event, {})
        signature = [KINDS.get(t, t if "record_param" in handler else None) for t in payload]
        if None in signature or handler.get("payload") != signature:
            raise ValueError(f"invalid child event {event}")
        if required_events is not None:
            required_events.add(event)
        declaration = f"{key}({variants[0]})" if payload else key
        args = [f"x{i}" for i in range(len(payload))]
        pattern = f"{key}({','.join(args)})" if args else key
        values = ",".join(f"serde_json::json!({v})" for v in args)
        declarations.append(declaration)
        arms.append(f'            {msg}::{pattern} => root.on("{event}", &[{values}]),')
    sync = "\n".join(
        f"                {i} => {{ {assign(name, ty)} }}"
        for i, (name, ty) in sorted(fields.items()))
    source = f"""
#[derive(Debug, Clone, PartialEq)]
pub enum {msg} {{ {", ".join(declarations)} }}
impl {store} {{
    fn on(&mut self, msg: {msg}) {{
        let owner = self.__owner.as_ref().expect("unbound AC Store");
        let mut root = owner.0.borrow_mut();
        match msg {{
{chr(10).join(arms)}
        }}.expect("AC child event");
        let changes = root.changes(owner.1, true).expect("AC child state");
        drop(root);
        for (i, value) in changes.fields {{
            match i {{
{sync}
                _ => {{}}
            }}
        }}
    }}
}}
"""
    return "\n    __owner: Option<AcInstance>,", f"self.{root_alias}.__owner=Some(self.__ac.clone());", source
