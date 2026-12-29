"""Prepare a Windows A2R control or explicit mixed Store target for Calendar.

Use the same release SDK as the AC host. This command only builds. Run the
isolated executable with --self-check separately, before opening its window.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import time


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def prepare(args):
    start = time.perf_counter()
    out = args.out
    if out.is_relative_to(args.project):
        raise ValueError("the output must be outside the application checkout")
    out.mkdir(parents=True)
    os.environ.update(TEMP=str(out), TMP=str(out), CARGO_NET_OFFLINE="true")

    # Never stage generated/developer files such as screenshots from src/front/tmp.
    def git(*cmd):
        return subprocess.check_output(["git", "-C", args.project, *cmd]).decode("utf8").strip()

    inputs = ["src", "vendor", "pac.at", "scripts/build-native.py", "scripts/native-smoke.rs"]
    revision = git("rev-parse", "HEAD")
    if git("status", "--porcelain", "--untracked-files=no", "--", *inputs):
        raise ValueError("expected unmodified tracked Calendar inputs")
    files = git("ls-files", "-z", "--", *inputs).rstrip("\0").split("\0")
    stage = out / "project"
    for path in files:
        (stage / path).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(args.project / path, stage / path)
    sdk = {"release": str(args.sdk), "rlibs": {}}
    for name in ("auto_ui_runtime", "auto_host_runtime", "a2r_std", "serde", "serde_json"):
        lib, = (args.sdk / "deps").glob(f"lib{name}-*.rlib")
        sdk["rlibs"][name] = lib.name
    manifest = out / "sdk.json"
    manifest.write_text(json.dumps(sdk, indent=2), encoding="utf8")

    # The application already supplies its typed A2R compatibility adapter,
    # native repository integration, embedded icon and built-in smoke checks.
    os.chdir(stage)
    script = runpy.run_path("scripts/build-native.py")
    version = re.search(r'(?m)^version: "(\d+\.\d+\.\d+)"', Path("pac.at").read_text("utf8"))[1]
    native = script["generate"](args.root, out, args)
    generated = native / "generated/src/main.rs"
    # The mixed target shares the native Store, child components, utility
    # functions and in-process repository with the A2R baseline. Keep the
    # complete AC root as a distinct generated input for inspection.
    merged = generated.read_text("utf8")
    link, artifacts = [], []
    mode = "a2r"
    external = args.root / "auto-todo/src/front/components/fp_schedule_tasks_panel.at"
    if args.ac_receipt:
        # The static package executes the application, including Store events.
        # Retain only view helpers, native controls and the in-process API.
        import calendar_service
        import emit_root
        from linked_store import linked_surface
        mode = "ac-static-native-host"
        package = json.loads(args.ac_receipt.read_bytes())
        if package["build"]["version"] != version:
            raise ValueError("AC package does not match application version")
        graph = sorted((native/"src/front").rglob("*.at")) + [external]
        tracked = {sha(p) for p in graph}
        tracked.update(sha(p) for p in (native/"vendor").rglob("*.at"))
        tracked.update(sha(p) for p in external.parent.glob("*.at"))
        tracked.add(sha(native/"src/back/api.at"))
        for unit in package["modules"]:
            if unit["source_sha256"] not in tracked:
                raise ValueError(f"unverified package module {unit['key']}")
        link.extend(emit_root.emit(args.ac_receipt, native))
        merged = linked_surface(args.ac_surface, native, graph, package, merged)
        artifacts += [args.ac_surface, args.ac_receipt, native/"root.rs", native/"surface.json",
                      native/"ac_root.rs", native/"link.rsp", native/"calendar_service.rs",
                      native/"calendar_service.json", native/"host.rs"]
    elif args.ac_surface:
        from store_root import compile_root
        mode = "ac-store-rust"
        units = sorted((native/"src/front").rglob("*.at")) + [external]
        component = compile_root(args.ac_surface, args.ac_bridge, native, units)
        root = native/"root.rs"
        root.write_text(component, encoding="utf8")
        marker = "#[derive(Clone, Debug, PartialEq)]\npub enum AppMsg"
        if merged.count(marker) != 1:
            raise ValueError("expected exactly one generated root")
        start_at = merged.index(marker)
        end_at = merged.index("// Auto-generated from Auto language", start_at)
        removed = merged[start_at:end_at]
        if removed.count("impl Component for App {") != 1 or removed.count("impl Component for ") != 1:
            raise ValueError("ambiguous root boundary")
        merged = merged[:start_at] + component + "\n" + merged[end_at:]
        link.append(f"-Clink-arg={native/'events.obj'}")
        artifacts += [args.ac_surface, args.ac_bridge, root, native/"surface.json",
                      native/"events.json", native/"events.obj"]
    rust = script["adapt"](merged, version)
    if args.ac_receipt:
        host = native / "host.rs"
        host.write_text(rust, encoding="utf8")
        calendar_service.prepare(args.ac_receipt, host, native/"src/back/api.at", native)
        rust += '\ninclude!("calendar_service.rs");\nmod ac_root {include!("ac_root.rs");}\n'
    # Accept older cached A2R generators as well as the cfg-gated entry.
    if "iced::run_app::<App>();" not in rust:
        dev = "return auto_ui_runtime::ui::iced::run_app_devtools::<App>();"
        if rust.count(dev) != 1:
            raise ValueError("unknown Calendar release entry")
        rust = rust.replace(dev, "return auto_ui_runtime::ui::iced::run_app::<App>();")
    entry = "fn main() -> auto_ui_runtime::ui::AppResult<()> {"
    if rust.count(entry) != 1:
        raise ValueError("unexpected Calendar entry point")
    # Use the native CPU renderer on machines with slow GPU adapter discovery.
    # Respect an explicit renderer preference. This precedes thread startup.
    rust = rust.replace(entry, entry + """
    if std::env::var_os("ICED_BACKEND").is_none() {
        std::env::set_var("ICED_BACKEND", "tiny-skia");
    }""")
    source = native / "native.rs"
    source.write_text(rust, encoding="utf8")
    icon = script["windows_resource"](native, args.root, version)
    exe = out / "bin/auto-calendar.exe"
    exe.parent.mkdir()
    link_start = time.perf_counter()
    script["compile_cached"](manifest, source, native / exe.name,
                             ["-Clink-arg=/STACK:268435456", f"-Clink-arg={icon}", *link])
    (native / exe.name).rename(exe)
    inputs = {path: sha(stage / path) for path in files}
    if git("rev-parse", "HEAD") != revision or any(
        sha(args.project / name) != digest or
        (name.startswith(("src/", "vendor/")) and sha(native / name) != digest)
        for name, digest in inputs.items()
    ):
        raise ValueError("Calendar inputs changed during build")
    record = dict(backend=mode, link_ms=round((time.perf_counter()-link_start)*1000), version=version, commit=revision, inputs=inputs,
                  compile_ms=round((time.perf_counter() - start) * 1000),
                  rustc=subprocess.check_output(["rustc", "-V"], text=True).strip(),
                  exe_bytes=exe.stat().st_size, exe_sha256=sha(exe),
                  artifacts={str(f): sha(f) for f in (args.auto, args.auto_ui_tool,
                                                       generated, source, icon, manifest, external, *artifacts)})
    (out / "build.json").write_text(json.dumps(record, indent=2), encoding="utf8")
    print(exe, record["exe_sha256"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("root", "project", "auto", "auto-ui-tool", "sdk", "out"):
        parser.add_argument("--" + name, type=lambda p: Path(p).resolve(), required=True)
    parser.add_argument("--ac-surface", type=lambda p: Path(p).resolve())
    parser.add_argument("--ac-bridge", type=lambda p: Path(p).resolve())
    parser.add_argument("--ac-receipt", type=lambda p: Path(p).resolve())
    options = parser.parse_args()
    if int(bool(options.ac_surface)) != int(bool(options.ac_bridge)) + int(bool(options.ac_receipt)):
        parser.error("--ac-surface needs exactly one of --ac-bridge or --ac-receipt")
    prepare(options)
