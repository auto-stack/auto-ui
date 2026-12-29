"""Bind a native AutoUI App to ac.static/1 instead of a Rust update method.

This adapter retains the target's typed Rust projections, controls, children
and in-process service. The complete root and Store state, initialization
and handler implementations come from the AC package.
"""
import re

from store_root import emit_surface


def linked_surface(tool, out, inputs, package, host):
    doc = emit_surface(tool, out/"surface.json", inputs, "App", static=True)
    face = doc["widgets"]["App"]
    root = face["static_root"]
    store = root["store"]
    if package["abi"] != "ac.static/1" or package["build"]["profile"] != "release":
        raise ValueError("expected a static release application")
    if package["root_component"]["name"] != "App" or package["source_sha256"] != doc["inputs"][face["source"]]:
        raise ValueError("root source mismatch")
    handlers = {e["msg"]: e for e in package["entries"] if e["kind"] == "handler"}
    kinds = {"String": "str", "i32": "int", "bool": "bool", "f32": "float"}
    for name in root["events"]:
        signature = [kinds[t] for t in face["messages"][name]]
        if handlers[name]["payload"] != signature:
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
    if set(bindings) != {f["name"] for f in package["cells"]}:
        raise ValueError("Store fields disagree with AC receipt")
    sync = "\n".join(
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
    (out/"root.rs").write_text(component, encoding="utf8")
    a = host.index("#[derive(Clone, Debug, PartialEq)]\npub enum AppMsg {")
    b = host.index("// Auto-generated from Auto language", a)
    if host[a:b].count("impl Component for ") != 1 or "\nfn " in host[a:b]:
        raise ValueError("expected an isolated root module")
    first = host.index(f"pub enum {store}Msg {{")
    i = host.rindex("#[derive", 0, first)
    j = host.index("#[allow(unused)]\nfn ", host.index(f"impl Component for {store}"))
    if not a < b <= i < j or host[i:j].count("impl Component for ") != 1:
        raise ValueError("expected an isolated Store")
    model = f"#[derive(Clone, Debug, Default)]\n{store_open}{fields}\n}}\nimpl {store} {{ fn new() -> Self {{ Self::default() }} }}\n"
    begin = host.index("    fn state_snapshot(&self)", host.index(f"impl Component for {store}"))
    end = host.index("\n    }", begin) + len("\n    }")
    model += "impl " + store + " {\n" + host[begin:end] + "\n}\n"
    source = host[:a] + component + "\n" + host[b:i] + model + host[j:]
    if f"{store}Msg" in source or f"impl Component for {store}" in source:
        raise ValueError("residual Rust Store logic")
    return source
