"""Generate a Calendar host service from the matching release A2R backend.

Run emit_root.py and this script with the same AC receipt and output directory.
Include calendar_service.rs at crate level alongside the generated ac_root.rs.
The optional --probe stages an isolated console regression driver. Compile it
separately with @link.rsp and the Calendar Rust SDK.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re

HERE = Path(__file__).resolve().parent


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def route_arms(api: str, backend: str) -> list[str]:
    pattern = re.compile(r'#\[api\(method = "(GET|POST)", path = "([^"]+)"\)\]\s+'
                         r'pub fn (\w+)\(([^)]*)\) (\w+)\s*\{')
    signatures = {name: (args, result) for name, args, result in
                  re.findall(r"^pub fn (\w+)\(([^)]*)\)\s*->\s*(\w+)\s*\{", backend, re.M)}
    arms = []
    seen = set()
    for method, path, name, fields, result in pattern.findall(api):
        # No external FP handlers or data-directory reconfiguration.
        if not path.startswith("/api/v1/") or name == "test_setup":
            continue
        args = [f.strip().split() for f in fields.split(",") if f.strip()]
        expected = ", ".join(f"{n}: " + {"str": "&str", "int": "i64", "bool": "bool"}[t] for n, t in args)
        if signatures.get(name) != (expected, result) or (method, path) in seen:
            raise ValueError(f"Calendar native endpoint drift at {name}")
        seen.add((method, path))
        service = {"GET": 1, "POST": 3}[method]
        names = ", ".join(json.dumps(n) for n, _ in args)
        call = ", ".join(f'args.{t}("{n}")?' for n, t in args)
        arms.append(f'({service}, "{path}") => {{\n'
                    f'    let args = Args::parse(service, query, payload, &[{names}])?;\n'
                    f'    serde_json::to_vec(&api_impl::{name}({call})).map_err(|_| FAILURE)\n'
                    f'}}')
    if len(arms) != api.count('path = "/api/v1/') - api.count('pub fn test_setup('):
        raise ValueError("Calendar GET/POST contract has changed")
    return arms


def prepare(receipt: Path, native: Path, api: Path, out: Path, probe: bool = False):
    manifest = json.loads(receipt.read_bytes())
    if manifest["abi"] != "ac.static/1" or manifest["host"] != {
        "bind_entry": "acmod.host.bind.v1", "table_abi": "ac.host.table/1", "suspend_status": 1
    }:
        raise ValueError("Expected the static v1 AC host table")
    modules = {m["key"]: m["source_sha256"] for m in manifest["modules"]}
    if modules.get("back::api") != digest(api):
        raise ValueError("Calendar API file does not match the AC receipt")
    services = [(s["symbol"], s["sig"]) for s in manifest["host_services"]]
    if sorted(services) != [("auto.http.get-json.v1", "(str)->json"),
                            ("auto.http.post-json.v1", "(str,str)->str")]:
        raise ValueError(f"Unsupported static host imports {services}")
    src = native.read_text("utf8")
    begin = src.index("pub mod types {")
    types_end = src.index("#[allow(dead_code)]\nfn __db2ui_", begin)
    proxy = src.index("pub mod work_items_proxy {", types_end)
    end = src.index("use std::sync::{LazyLock, Mutex};", proxy)
    backend = src[begin:types_end] + src[proxy:end]
    apis = backend[backend.index("pub mod api_impl {"):backend.index("pub mod db {")]
    arms = route_arms(api.read_text("utf8"), apis)
    # Nest the repository to avoid collisions with any native UI model.
    backend = re.sub(r'\bcrate::(db|api_impl|repository|types|work_items_proxy)::',
                     r'crate::calendar_host::\1::', backend)
    template = HERE / "calendar_host.rs"
    code = template.read_text("utf8").replace("// GENERATED ROUTES", ",\n".join(arms) + ",")
    code = code.replace("// GENERATED MODULES", backend)
    out.mkdir(exist_ok=True, parents=True)
    generated = out / "calendar_service.rs"
    generated.write_text(code, encoding="utf8")
    inputs = [receipt, native, api, template, Path(__file__), generated]
    if probe:
        driver = HERE / "calendar_host_probe.rs"
        (out / driver.name).write_bytes(driver.read_bytes())
        inputs.append(driver)
    record = {"routes": len(arms), "sha256": {str(path): digest(path) for path in inputs}}
    (out / "calendar_service.json").write_text(json.dumps(record, indent=2), encoding="utf8")
    print(generated, len(arms), "routes")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("receipt", "native", "api", "out"):
        parser.add_argument("--" + arg, required=True, type=Path)
    parser.add_argument("--probe", action="store_true", help="Stage the isolated regression driver")
    prepare(**vars(parser.parse_args()))
