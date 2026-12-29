"""Bind a native AutoUI App to ac.static/1 instead of a Rust update method.

This adapter retains the target's typed Rust projections, controls, children
and in-process service. The complete root and Store state, initialization
and handler implementations come from the AC package.
"""
import re

from store_root import emit_surface
from child_store import KINDS, child_bridge


def checked_handlers(package):
    missing = package.get("absent_handlers", [])
    if missing:
        raise ValueError("AC package omitted handlers: " +
                         ", ".join(f"{v['msg']} ({v['reason']})" for v in missing))
    result = {}
    for row in package["entries"]:
        if row["kind"] == "handler":
            if row["msg"] in result:
                raise ValueError(f"duplicate AC handler {row['msg']}")
            result[row["msg"]] = row
    return result


def timer_metadata(face, bindings, cells):
    # AutoUI projects a constant model.interval to its subscription rather
    # than a public field. Keep the AC value checked on every projection.
    if "interval" in bindings or not any(c["name"] == "interval" for c in cells):
        return set(), ""
    period = face.get("tick_ms")
    if type(period) is not int or not 0 < period <= 2**31 - 1 or not any(
            c["name"] == "interval" and c["type"] == "int" and c["width"] == 4 for c in cells):
        raise ValueError("invalid timer metadata")
    return {"interval"}, ('        assert_eq!(state.remove("interval").and_then(|v| v.as_i64()), '
                          f'Some({period}), "AC timer drift");\n')


def linked_surface(tool, out, inputs, package, host):
    doc = emit_surface(tool, out/"surface.json", inputs, "App", static=True)
    face = doc["widgets"]["App"]
    root = face["static_root"]
    store = root["store"]
    if package["abi"] != "ac.static/1" or package["build"]["profile"] != "release":
        raise ValueError("expected a static release application")
    if package["root_component"]["name"] != "App" or package["source_sha256"] != doc["inputs"][face["source"]]:
        raise ValueError("root source mismatch")
    handlers = checked_handlers(package)
    for name in root["events"]:
        signature = [KINDS[t] for t in face["messages"][name]]
        if handlers.get(name, {}).get("payload") != signature:
            raise ValueError(f"incompatible {name} payload")
    if set(root["events"]) != {k for k in handlers if not k.startswith("St_")}:
        raise ValueError("incomplete public event coverage")
    # Preserve the typed data transfer object. There must be no live native
    # implementation of the Store behind the generated AC view.
    store_open = f"pub struct {store} {{"
    if host.count(store_open) != 1:
        raise ValueError("ambiguous native Store")
    fields = host.split(store_open)[1].split("\n}")[0]
    field_names = set(re.findall(r"^\s*pub (\w+):", fields, re.M))
    bindings = {f"st_{name}":f"store.{name}" for name in field_names}
    bindings.update({name:name for name in face["fields"]})
    meta, checks = timer_metadata(face, bindings, package["cells"])
    if set(bindings) | meta != {f["name"] for f in package["cells"]}:
        other = {f["name"] for f in package["cells"]}
        raise ValueError(f"AC projection mismatch, missing {sorted(set(bindings)-other)}, extra {sorted(other-set(bindings))}")
    sync = checks + "\n".join(
        f'        self.{path}=serde_json::from_value(state.remove("{name}").expect("missing {name}")).expect("bad {name}");'
        for name,path in sorted(bindings.items()))
    component = root["rust"] + """
#[derive(Clone)]
struct AcInstance(std::rc::Rc<std::cell::RefCell<ac_root::Root>>);
impl AcInstance {
    fn new() -> Self {
        Self(std::rc::Rc::new(std::cell::RefCell::new(ac_root::Root::new().expect("AC init"))))
    }
}
impl std::fmt::Debug for AcInstance {
    fn fmt(&self, f:&mut std::fmt::Formatter<'_>)->std::fmt::Result { f.write_str("AcInstance") }
}
impl App {
    fn __ac_sync(&mut self) {
        let mut snapshot=self.__ac.0.borrow_mut().state().expect("AC state");
        let state=snapshot.as_object_mut().expect("expected a state object");
""" + sync + """
    }
}
"""
    a = host.index("#[derive(Clone, Debug, PartialEq)]\npub enum AppMsg {")
    b = host.index("// Auto-generated from Auto language", a)
    helper = host.find("#[allow(unused)]\nfn ", a, b)
    if helper >= 0:
        b = helper
    if host[a:b].count("impl Component for ") != 1 or "\nfn " in host[a:b]:
        raise ValueError("expected an isolated root module")
    first = host.index(f"pub enum {store}Msg {{")
    i = host.rindex("#[derive", 0, first)
    j = host.index("#[allow(unused)]\nfn ", host.index(f"impl Component for {store}"))
    if not a < b <= i < j or host[i:j].count("impl Component for ") != 1:
        raise ValueError("expected an isolated Store")
    owner, attach, forwarding = child_bridge(
        store, host, host[:a] + root["rust"] + host[b:i] + host[j:], handlers, field_names)
    if owner:
        component = component.replace("fn __ac_sync(&mut self) {", "fn __ac_sync(&mut self) {\n        " + attach)
    (out/"root.rs").write_text(component, encoding="utf8")
    model = f"#[derive(Clone, Debug, Default)]\n{store_open}{owner}{fields}\n}}\nimpl {store} {{ fn new() -> Self {{ Self::default() }} }}\n"
    begin = host.index("    fn state_snapshot(&self)", host.index(f"impl Component for {store}"))
    end = host.index("\n    }", begin) + len("\n    }")
    model += "impl " + store + " {\n" + host[begin:end] + "\n}\n"
    source = host[:a] + component + "\n" + host[b:i] + model + forwarding + host[j:]
    if f"impl Component for {store}" in source:
        raise ValueError("residual Rust Store logic")
    return source
