"""Forward typed child Store messages to the owning AC root."""
import re

KINDS = {"String": "str", "i32": "int", "bool": "bool", "f32": "float"}


def child_bridge(store, host, remaining, handlers, fields):
    msg = store + "Msg"
    # Retain only constructors that native children call. All other message
    # handlers are internal to AC and need no Rust stand-in.
    refs = re.findall(rf"\bself\.store\.on\({msg}::(\w+)", remaining)
    if len(refs) != remaining.count(msg):
        raise ValueError(f"unresolved child reference to {msg}")
    if not refs:
        return "", "", ""
    if re.search(r"\.store\.\w+\s*=(?!=)", remaining):
        raise ValueError("child writes directly to a projected Store")
    enum = host.split(f"pub enum {msg} {{", 1)[1].split("\n}", 1)[0]
    declarations, arms = [], []
    for key in sorted(set(refs)):
        variants = re.findall(rf"^    {key}(?:\(([^()]*)\))?,$", enum, re.M)
        if len(variants) != 1:
            raise ValueError(f"missing or ambiguous {msg}::{key}")
        payload = variants[0].split(", ") if variants[0] else []
        event = "St_" + key
        if any(t not in KINDS for t in payload) or handlers.get(event, {}).get("payload") != [
                KINDS[t] for t in payload]:
            raise ValueError(f"invalid child event {event}")
        declaration = f"{key}({variants[0]})" if payload else key
        args = [f"x{i}" for i in range(len(payload))]
        pattern = f"{key}({','.join(args)})" if args else key
        values = ",".join(f"serde_json::json!({v})" for v in args)
        declarations.append(declaration)
        arms.append(f'            {msg}::{pattern} => root.on("{event}", &[{values}]),')
    sync = "\n".join(
        f'        self.{name}=serde_json::from_value(state.remove("st_{name}").expect("missing st_{name}")).expect("bad st_{name}");'
        for name in sorted(fields))
    source = f"""
#[derive(Debug, Clone, PartialEq)]
pub enum {msg} {{ {", ".join(declarations)} }}
impl {store} {{
    fn on(&mut self, msg: {msg}) {{
        let mut root = self.__owner.as_ref().expect("unbound AC Store").0.borrow_mut();
        match msg {{
{chr(10).join(arms)}
        }}.expect("AC child event");
        let mut snapshot = root.state().expect("AC child state");
        drop(root);
        let state = snapshot.as_object_mut().expect("AC child object");
{sync}
    }}
}}
"""
    return "\n    __owner: Option<AcInstance>,", "self.store.__owner=Some(self.__ac.clone());", source
