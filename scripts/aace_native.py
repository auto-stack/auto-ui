"""Lower a checked component to an in-process AutoUI desktop application."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from aace_link import link
from aace_ui_package import resolve_themes
from aace_view import ViewProgram


def _rust_string(value):
    # JSON's common string escapes are valid Rust for the checked literals.
    if any(ord(c) < 32 for c in value):
        raise ValueError("control character in desktop string")
    return json.dumps(value, ensure_ascii=False)


def _view(node):
    # Write constructors at build time. No expression or event interpreter is
    # shipped. Widget text indices refer to the corresponding evaluation slots.
    pairs = []
    for key, value in node.items():
        if key == "children":
            expr = "[" + ",".join(map(_view, value)) + "]"
        elif key == "text" and node["kind"] == "text":
            expr = f"texts[{value}]"
        elif isinstance(value, str):
            expr = _rust_string(value)
        else:
            expr = json.dumps(value)
        pairs.append(f"{_rust_string(key)}: {expr}")
    return "{" + ", ".join(pairs) + "}"


def emit(hir, lowered, backend):
    fields = hir["fields"]
    slots = len(fields)

    def field(key):
        info = fields[key]
        source = 'self.slots[' + str(info['slot']) + ']'
        return {"int": source, "bool": f"({source} != 0)",
                "str": f"pool({source})"}[info["type"]]

    # Both native paths use the exact same display and routing code. Calls to
    # generated functions supply model values, mutations and literal identities.
    handlers = []
    for name, statements in lowered["handlers"].items():
        lines = []
        for stmt in statements:
            lhs = 'self.slots[' + str(stmt['slot']) + ']'
            arg = lhs if stmt["read"] else ""
            lines.append(f"{lhs} = backend::{stmt['function']}({arg})?;")
        handlers.append(f"            {_rust_string(name)} => {{ {' '.join(lines)} }}")
    init = ", ".join(f'backend::{f}().expect("model initializer")' for f in lowered["initial"])
    texts = []
    for parts in lowered["texts"]:
        expr = ["String::new()"]
        for part in parts:
            if "field" in part:
                expr.append(f"&{field(part['field'])}.to_string()")
            else:
                expr.append(f'pool(backend::{part["literal_fn"]}().expect("text literal"))')
        texts.append(" + ".join(expr))
    pool = ", ".join(map(_rust_string, lowered["strings"]))
    model = ", ".join(f"{_rust_string(key)}: {field(key)}" for key in fields)
    design = hir["design"]
    theme = field(design["theme"]) if design["theme"] else '"Auto"'
    dark = "false"
    if design["mode"]:
        choices = json.dumps(design["dark_when"])
        dark = f"{choices}[{field(design['mode'])} as usize]"
    keys = ", ".join(f"{_rust_string(k)}: {_rust_string(v)}" for k, v in hir["bindings"].items())
    return f"""// Generated from {hir['source_sha256']} by the AACE desktop driver.
mod backend {{
{backend}
}}
use serde_json::{{json, Value}};

pub const TITLE: &str = {_rust_string(hir["desktop"].get("title", hir["component"]))};
pub const WINDOW: &str = {_rust_string(hir["desktop"].get("window", ""))};
const STRINGS: &[&str] = &[{pool}];
fn pool(id: i32) -> &'static str {{ STRINGS[id as usize] }}

#[derive(Clone)]
pub struct App {{
    slots: [i32; {slots}],
}}

impl App {{
    pub fn new() -> Self {{
        Self {{ slots: [{init}] }}
    }}

    pub fn dispatch(&mut self, event: &str) -> Result<(), String> {{
        match event {{
{chr(10).join(handlers)}
            _ => return Err(format!("unknown event {{event}}")),
        }}
        Ok(())
    }}

    pub fn frame(&self, seq: u64) -> Value {{
        let texts: Vec<String> = vec![{', '.join(texts)}];
        json!({{
            "seq": seq, "model": {{{model}}}, "texts": texts,
            "theme": {theme}, "dark": ({dark}), "bindings": {{{keys}}},
            "view": {_view(hir["view"])}
        }})
    }}
}}
"""


def build(opts):
    from aace_ui import read_tree, digest, write_json
    from aace_ui_hir import component_hir, lower_scalars
    from aace_ui_codegen import compile_functions

    out, source = opts.out, opts.source
    out.mkdir(parents=True, exist_ok=False)
    raw = source.read_bytes()
    result = subprocess.run([opts.frontend, source], cwd=out, capture_output=True, timeout=8)
    (out / "frontend.stderr").write_bytes(result.stderr)
    (out / "frontend.stdout").write_bytes(result.stdout)
    report, marker, tail = result.stdout.decode("utf-8").partition("\nEND_AST\n")
    if result.returncode or not marker or tail:
        raise ValueError("UI parser failed: " + report[:500])
    tree = read_tree(raw, report + "\n")
    for item in tree.children:
        if item.one().kind == "fn-item":
            raise item.error("native top-level functions are not supported")
    program = ViewProgram(tree)
    package = resolve_themes(source, tree)
    hir = component_hir(tree, program.blueprint(), package)
    write_json(out / "themes.json", package)
    write_json(out / "component.json", hir)
    code = lower_scalars(hir)
    write_json(out / "lowering.json", code)
    backend, obj = compile_functions(code["functions"], opts.backend, opts.cli, opts.sdk, out / "code")
    if (obj is not None) != (opts.backend == "aac"):
        raise ValueError("missing or unexpected native library")
    rust = emit(hir, code, backend)
    if source.read_bytes() != raw or resolve_themes(source, tree) != package:
        raise ValueError("component or dependency changed during compilation")
    exe = link(out, rust, Path(package["path"]), opts.target, obj, release=not opts.dev)
    if source.read_bytes() != raw or resolve_themes(source, tree) != package:
        raise ValueError("component or dependency changed during link")
    binary = exe.read_bytes()
    if binary[:2] != b"MZ" or any(token in binary for token in
                                  (b"AACE_EVENT ", b"aav-ui.exe", b"pub theme Auto =", raw)):
        raise ValueError("unexpected runtime input in desktop image")
    write_json(out / "build.json", dict(
        backend=opts.backend, profile="dev" if opts.dev else "release",
        source=str(source), source_sha256=digest(source), frontend_sha256=digest(opts.frontend),
        component_sha256=digest(out / "component.json"), codegen_sha256=digest(out / "code/codegen.json"),
        app_sha256=digest(out / "project/src/app.rs"),
        palettes_sha256=digest(out / "project/src/palettes.json"),
        executable=str(exe), bytes=len(binary), sha256=digest(exe)))
    return exe


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", required=True, choices=["aac", "aa2r"])
    parser.add_argument("--dev", action="store_true", help="use Cargo's development host profile")
    parser.add_argument("--lang", type=Path, default=Path(__file__).resolve().parents[2] / "auto-lang")
    for key in ("source", "frontend", "out", "target", "cli", "sdk"):
        parser.add_argument("--" + key, type=lambda s: Path(s).resolve(), required=True)
    opts = parser.parse_args()
    sys.path.insert(0, str(opts.lang.resolve() / "scripts"))
    try:
        print(build(opts))
    except (ValueError, OSError, RuntimeError, subprocess.SubprocessError) as e:
        parser.exit(1, f"AACE desktop: {e}\n")
