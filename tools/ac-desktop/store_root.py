"""Build an AURA root against a typed native Store and an AC event object.

This is an interop target. The native store, service and typed projections
are compiled by the Rust toolchain. The event programs are AC objects.
"""
import hashlib
import json
import os
import re
from pathlib import Path
import subprocess


def emit_surface(tool, path, inputs, root=None, *, allow_native=False, local_names=None, static=False, independent=False):
    env = dict(os.environ, RUST_MIN_STACK="33554432")
    env.pop("AC_STORE_ROOT", None)
    env["AC_LINK_STATIC"] = "1" if static else "0"
    env["AC_HOST_FRONT"] = "1" if independent else "0"
    env.pop("AC_STORE_LOCAL_NAMES", None)
    if local_names:
        env["AC_STORE_LOCAL_NAMES"] = json.dumps(local_names)
    env.pop("AC_STORE_INTEROP", None)
    if allow_native:
        env["AC_STORE_INTEROP"] = "1"
    if root:
        env["AC_STORE_ROOT"] = root
    paths = [Path(p).resolve(strict=True) for p in inputs]
    subprocess.run([tool, path, *paths], env=env, check=True)
    doc = json.loads(path.read_bytes())
    if (doc["abi"] != "auto.ui.surface/1" or len(doc["inputs"]) != len(paths)
            or doc["inputs"] != {str(p): hashlib.sha256(p.read_bytes()).hexdigest() for p in paths}):
        raise ValueError("surface does not match source graph")
    return doc


def compile_root(tool, bridge, out, inputs, name="App", *, allow_native=False, local_names=None):
    doc = emit_surface(tool, out/"surface.json", inputs, name, allow_native=allow_native, local_names=local_names)
    root = doc["widgets"][name]["store_root"]
    program, names = root["program"], root["events"]
    native = set(root.get("native_handlers", {}))
    if (native and not allow_native) or native.intersection(names):
        raise ValueError("invalid native handler ownership")
    if (program["abi"] != "ac.store/1" or not names or len(set(names)) != len(names)
            or (set(names) | native) != set(doc["widgets"][name]["messages"]) - {"__MenubarToggle", "__MenubarClose"}
            or len(names) != len(program["handlers"])):
        raise ValueError("incomplete AC Store message coverage")
    source = out/"events.json"
    source.write_text(json.dumps(program, indent=2), encoding="utf8")
    subprocess.run([bridge, source, out/"events.obj"], check=True)
    return root["rust"]

def link_app_root(tool, bridge, out, inputs, application, *, allow_native=False):
    """Keep all peer widgets and module functions in a generated native host.

    This adapter requires a single App in a compiler-delimited module. Resolve
    private helper collisions before emission so string literals stay intact.
    """
    marker = "#[derive(Clone, Debug, PartialEq)]\npub enum AppMsg {"
    boundary = "// Auto-generated from Auto language"
    if application.count(marker) != 1:
        raise ValueError("expected one generated AppMsg")
    i = application.index(marker)
    end = application.index(boundary, i)
    helpers = application.find("#[allow(unused)]\nfn ", i, end)
    j = end if helpers == -1 else helpers
    removed = application[i:j]
    if removed.count("impl Component for App {") != 1 or removed.count("impl Component for ") != 1:
        raise ValueError("ambiguous root boundary")
    pairs = re.findall(r"^fn (__auto_mod_\d+_(\w+))\(", application[j:end], re.M)
    aliases = {name: symbol for symbol, name in pairs}
    if len(aliases) != len(pairs):
        raise ValueError("ambiguous private function binding")
    root = compile_root(tool, bridge, out, inputs, allow_native=allow_native, local_names=aliases)
    (out/"root.rs").write_text(root, encoding="utf8")
    return application[:i] + root + "\n" + application[j:]
