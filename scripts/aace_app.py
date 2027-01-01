"""Build an unmodified desktop AutoUI package on the AACE pilot path."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import subprocess
import sys
import time

import aace_app_window
from aace_app_package import resolve_app

LANG = Path(__file__).resolve().parents[2] / "auto-lang"
sys.path.insert(0, str(LANG / "scripts"))
from aace_ui import digest, read_tree, require, write_json
from aace_app_records import desktop_program
from aace_app_codegen import compile_app


def analyze(package, frontend, folder, jobs):
    folder.mkdir()
    modules = package["modules"]

    def parse(k):
        path = Path(modules[k]["path"])
        require(digest(path) == modules[k]["sha256"], f"module changed: {k}")
        data = path.read_bytes()
        start = time.perf_counter()
        result = subprocess.run([frontend, path], capture_output=True, timeout=60, cwd=folder)
        raw = result.stdout
        output = folder / f"{k}.out"
        output.write_bytes(raw)
        report, mark, tail = raw.decode("utf-8").replace("\r\n", "\n").partition("\nEND_AST")
        require(result.returncode == 0 and mark and not tail.strip(),
                f"frontend rejected {k}: {raw[:300]} {result.stderr[:100]}")
        require(digest(path) == modules[k]["sha256"], f"changed during parse: {k}")
        tree = read_tree(data, report)
        return tree, dict(source=digest(path), ast=digest(output),
                          seconds=time.perf_counter() - start)

    order = package["order"]
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        trees, stats = zip(*pool.map(parse, order))
    write_json(folder / "index.json", dict(frontend=digest(frontend), modules=dict(zip(order, stats))))
    entry = package["entry_module"]
    parsed = dict(zip(order, trees))
    program = desktop_program(parsed, entry, {k: v["imports"] for k, v in modules.items()})
    verify_widget(parsed[entry], package, program)
    return program


def verify_widget(root, package, program):
    """Fail before code generation if the desktop layout omitted a declaration."""
    import json
    from collections import Counter
    from aace_app_view import emit, TYPES
    from aace_app_ir import role, parts, message_types

    _, view = emit(root.source.decode("utf8"), package)
    nodes = list(root.walk())
    find = lambda kind: [t for t in nodes if t.kind == kind]
    controls = Counter(t.text().split()[0] for t in nodes if t.kind in (
        "age-view-element", "age-view-compound-element", "age-view-if", "age-text-props",
        "age-text-bare", "age-text-item", "age-view-for"))
    fields, records = {}, {}
    for field in find("age-model-field"):
        name = role(field, "field")
        if parts(field, "age-view-data-lit"):
            records[name] = [
                {role(x, "key"): json.loads(role(x, "value"))
                 for x in parts(record, "age-view-data-field")}
                for record in field.walk() if record.kind == "age-view-data-record"
            ]
            if name in program.fields:
                fields[name] = "Vec<serde_json::Value>"
        else:
            fields[name] = TYPES[role(field, "ty")]
    expected = {
        "fields": fields,
        "records": records,
        "messages": {role(t, "name"): [TYPES[t0] for t0 in message_types(t)]
                     for t in find("age-msg-variant")},
        "keys": {json.loads(role(t, "key")): role(t, "handler") for t in find("age-bind-key")},
        "styles": {role(t, "name"): role(t, "value") for t in find("style-item")},
        "controls": controls,
    }
    # Inline handlers have no msg declarations. Verify their typed ABI and
    # binding targets separately, including the inert-button sentinel.
    synthetic = {f.name: ["String"] if f.input_field else []
                 for f in program.functions if f.handler and not f.initializer
                 and f.name not in expected["messages"]}
    inferred = {k: [TYPES[ty] for ty in types] for k, types in program.inferred_messages.items()}
    require(inferred == view.get("inferred_messages", {}), "inferred handler mismatch")
    for name in inferred:
        synthetic.pop(name, None)
    if program.no_action:
        synthetic["__NoAction"] = []
    expected["synthetic"] = synthetic
    expected["inline_inputs"] = {f.input_field: f.name for f in program.functions if f.input_field}
    for key, value in expected.items():
        require(value == view[key], f"desktop projection mismatch: {key}")
    require(list(view["computed"]) == [role(t, "name") for t in find("age-computed-property")],
            "computed projection mismatch")


def main():
    arg = argparse.ArgumentParser(description=__doc__)
    for key in ("source", "sdk", "out", "frontend", "target", "vm-src"):
        arg.add_argument("--"+key, type=lambda s: Path(s).resolve(), required=key != "vm-src")
    arg.add_argument("--backend", choices=("aav", "aac", "aa2r"), required=True)
    arg.add_argument("--jobs", default=3, type=int, choices=range(1, 9))
    arg.add_argument("--stage-only", action="store_true",
                     help="Emit Cargo project and stage.json without running cargo build (for Rust CLI driver)")
    arg.add_argument("--async-read", action="append", default=[],
                     help="Opt-in read-only async handler binding as <Msg>=<fn> (repeatable)")
    arg.add_argument("--profile", choices=("standard", "compact"), default="standard",
                     help="Host release profile: standard (default) or compact (opt-in size-optimized LTO+abort)")
    a = arg.parse_args()
    if (a.backend == "aav") != bool(a.vm_src):
        arg.error("use --vm-src only and always with --backend aav")
    async_reads = {}
    for spec in a.async_read:
        if "=" not in spec:
            arg.error(f"invalid --async-read {spec!r} (expected <Msg>=<fn>)")
        msg_name, fn_name = spec.split("=", 1)
        if not msg_name or not fn_name:
            arg.error(f"invalid --async-read {spec!r} (expected <Msg>=<fn>)")
        async_reads[msg_name] = fn_name
    a.out.mkdir(parents=True)
    start = time.perf_counter()
    package = resolve_app(a.source)
    write_json(a.out / "package.json", package)
    if package.get("store"):
        from aace_store_compile import compile_store
        analyzed = time.perf_counter()
        rust, lib = compile_store(package, a.frontend, a.out, a.backend, a.sdk, a.vm_src, a.jobs,
                                  async_reads=async_reads or None)
    else:
        require(not async_reads, "--async-read requires a Store package")
        p = analyze(package, a.frontend, a.out / "ast", a.jobs)
        analyzed = time.perf_counter()
        rust, lib = compile_app(p, a.backend, a.sdk, a.out / "code", a.vm_src, a.jobs)
    generated = time.perf_counter()
    source = Path(package["entry"]).read_bytes().decode("utf8")
    require(package == resolve_app(a.source), "package changed during compilation")
    if a.stage_only:
        staged = aace_app_window.build(
            a.out, a.source, source, rust, a.target, lib,
            stage_only=True, async_reads=async_reads or None, profile=a.profile,
        )
        write_json(a.out / "stage.json", dict(
            schema="aace.desktop.stage/1",
            backend=a.backend,
            profile=a.profile,
            package=package["package_sha256"],
            package_id=staged["package_id"],
            crate_name=staged["crate_name"],
            manifest_path=staged["manifest_path"],
            bin_name=staged["bin_name"],
            release=staged["release"],
            async_reads=async_reads,
            frontend_seconds=analyzed - start,
            compile_seconds=generated - analyzed,
        ))
        print(staged["manifest_path"])
        return
    exe = aace_app_window.build(
        a.out, a.source, source, rust, a.target, lib,
        async_reads=async_reads or None, profile=a.profile,
    )
    write_json(a.out / "build.json", dict(backend=a.backend, profile=a.profile,
               package=package["package_sha256"],
               frontend_seconds=analyzed-start, compile_seconds=generated-analyzed,
               link_seconds=time.perf_counter()-generated, executable=str(exe),
               bytes=exe.stat().st_size, sha256=digest(exe)))
    print(exe)


if __name__ == "__main__":
    main()
