"""Keep the native control tree and API while AC owns App and Store."""
import json
from pathlib import Path
import shutil
import subprocess

from emit_root import emit
from linked_store import linked_surface


def package_args(o, project, version):
    stage = o.out/"inputs"
    args = [o.ac_native, "build-package", project/"src/front", "--entry", "app::app",
            "--version", version, "--release", "--static", "--output", o.out/"package"]
    for name in ("ac_text_runtime.lib", "ace_collections_runtime.lib"):
        args.extend(["--support-lib", o.support_dir/name])
    if o.app == "edit":
        for name in ("file-dialog", "command-palette", "pagination"):
            args.extend(["--package", name.replace("-", "_") + "=" + str(stage/"auto-ui/packages"/name)])
    else:
        args.extend(["--theme", project/"vendor/themes/themes.at"])
    args.extend(["--package", "bps.navigation.filetree=" + str(stage/"auto-lang/packages/blueprints/navigation/filetree"),
                 "--back-api", project/"src/back/api.at"])
    return list(map(str, args))


def compile_package(o, project, version, env):
    args = package_args(o, project, version)
    (o.out/"package-args.json").write_text(json.dumps(args, indent=2), encoding="utf8")
    with (o.out/"package.log").open("wb") as log:
        subprocess.run(args, cwd=o.out, env=env, stdout=log, stderr=subprocess.STDOUT, check=True)
    return o.out/"package/app.acstatic.json"


def link(o, project, source, inputs, version, paths):
    out = o.out
    package = json.loads(o.ac_receipt.read_bytes())
    if package["build"]["version"] != version:
        raise ValueError("AC package does not match application version")
    tracked = set(inputs.values())
    for unit in package["modules"]:
        if unit["source_sha256"] not in tracked:
            raise ValueError(f"unverified AC source {unit['key']}")
    source = linked_surface(o.ac_surface, out, paths, package, source)
    args = emit(o.ac_receipt, out, api=project/"src/back/api.at", native=source)
    if not (out/"desktop_api.rs").is_file():
        raise ValueError("editor requires the merged application API")
    tools = Path(__file__).resolve().parent
    if "mod __native_editor_ops {" not in source:
        ui = tools.parents[1]/"crates/auto-ui-compiler/src/ui_gen"
        source += "\nmod __native_editor_ops {\n" + "\n".join(
            (ui/f"editor_{name}.rs").read_text("utf8") for name in ("bridge", "anchor", "outline")) + "\n}\n"
    if package["host"]["table_abi"] == "ac.host.table/10":
        shutil.copyfile(tools/"editor_desktop_ops.rs", out/"desktop_ops.rs")
        source += '\n#[path="desktop_ops.rs"] mod __ac_desktop_ops;\n'
    source += "\nmod desktop_api;\nmod editor_host;\nmod ac_root;\n"
    return source, args
