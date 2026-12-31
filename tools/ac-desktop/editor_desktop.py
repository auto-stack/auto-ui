"""Build Windows native controls, AC Store comparisons and static AC guests.

The Rust emitter generates the native host and backend.
AC Store replaces the App message handlers supported by the AC event ABI.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import time

from store_root import link_app_root


def digest(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def sidecars(pac):
    """Read literal rust_sidecar module lists without admitting unrelated Rust files."""
    tokens = [m[0] for m in re.finditer(
        r'"(?:\\.|[^"\\])*"|//[^\n]*|#[^\n]*|/\*.*?\*/|\w+|\S',
        pac.read_text("utf8"), re.S) if not m[0].startswith(("//", "#", "/*"))]
    if "rust_sidecar" not in tokens:
        return {}
    rest = iter(tokens[tokens.index("rust_sidecar") + 1:])
    first = next(rest, None)
    if (next(rest, None) if first == ":" else first) != "{":
        raise ValueError("expected a literal rust_sidecar block")
    result = {}
    for token in rest:
        if token == "}":
            return result
        if token != "modules":
            continue
        if (next(rest, None), next(rest, None)) != (":", "["):
            raise ValueError("expected a literal rust_sidecar.modules list")
        for entry in rest:
            if entry == "]":
                break
            if entry == ",":
                continue
            if not entry.startswith('"'):
                raise ValueError("expected a literal sidecar path")
            name, _, rel = json.loads(entry).partition(":")
            name, rel = name.strip(), rel.strip().replace("\\", "/")
            if (not re.fullmatch(r"[a-z_][a-zA-Z_0-9]*", name) or name in result
                    or not rel.endswith(".rs") or ":" in rel
                    or any(part in ("", ".", "..") for part in rel.split("/"))):
                raise ValueError(f"invalid Rust sidecar {entry}")
            result[name] = rel
    raise ValueError("unterminated rust_sidecar block")


def stage_native_modules(project, out):
    # rustc builds out/native.rs, not generated/src/main.rs. Its mod declarations
    # therefore need the generator's named module files next to the new crate root.
    for name, rel in sidecars(project / "pac.at").items():
        source = project / "generated/src" / (name + ".rs")
        if digest(source) != digest(project / rel):
            raise ValueError(f"generated sidecar changed: {name}")
        with (out / source.name).open("xb") as dst:
            dst.write(source.read_bytes())


def stage(root, out, name):
    project = Path("auto-edit/specs/auto-edit" if name == "edit" else "auto-jade")
    modules = [project, Path("auto-lang/packages/blueprints")]
    if name == "edit":
        modules.append(Path("auto-edit/specs/stylekit"))
        modules.extend(Path("auto-ui/packages") / pkg for pkg in
                       ("file-dialog", "command-palette", "pagination"))
    inputs = {}
    for module in modules:
        origin = root / module
        entries = subprocess.check_output(
            ["git", "-C", origin, "ls-files", "-z", "--", "."]
        ).decode("utf8").split("\0")
        rust = set()
        if module == project:
            rust = set(sidecars(origin / "pac.at").values())
            for rel in rust:
                src = origin / rel
                if (rel not in entries or not src.is_file()
                        or not src.resolve().is_relative_to(origin.resolve())):
                    raise ValueError(f"sidecar must be a tracked file in the package: {rel}")
        for rel in entries:
            if rel not in rust and not rel.endswith((".at", "theme-package.json")):
                continue
            if module == project and rel not in rust and not rel.startswith(("src/", "vendor/")) and rel != "pac.at":
                continue
            src, dst = origin / rel, out / module / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(src, dst)
            inputs[(module / rel).as_posix()] = digest(dst)
    return out / project, inputs


def controls(root, project, name):
    files = sorted((project / "src/front").rglob("*.at"))
    if name == "edit":
        packages = project.parents[2] / "auto-ui/packages"
        files += [packages / p for p in (
            "file-dialog/file_dialog.at", "command-palette/command_palette.at",
            "command-palette/palette_data.at", "command-palette/palette_search.at",
            "pagination/pagination_control.at")]
    else:
        files += [project.parent / "auto-lang/packages/blueprints/navigation/filetree" / p
                  for p in ("tree_util.at", "tree_icon.at")]
    return files


def sync_entry(source, app):
    dev = "return auto_ui_runtime::ui::iced::run_app_devtools::<App>();"
    prod = "return auto_ui_runtime::ui::iced::run_app::<App>();"
    main = "fn main() -> auto_ui_runtime::ui::AppResult<()> {"
    if main not in source or source.count(main) != 1:
        raise ValueError("expected one native desktop entry")
    if not source.count(prod) and source.count(dev) == 1:
        source = source.replace(dev, prod)
    if source.count(prod) != 1:
        raise ValueError("the native generator must emit a production entry")
    if app == "edit":
        source = '#![cfg_attr(windows, windows_subsystem="windows")]\n' + source
    # Both controls must use the same renderer even when started from Explorer.
    # Avoid waiting for adapter discovery before the first frame.
    return source.replace(main, main + '\n    if std::env::var_os("ICED_BACKEND").is_none() '
                          '{std::env::set_var("ICED_BACKEND","tiny-skia");}')


def compiler_args(opts, res):
    deps = opts.sdk / "deps"
    flags = ["rustc", "--edition=2021", "--crate-name", "auto_" + opts.app, "--cfg",
             'feature="ui-iced"', "-Awarnings", "--error-format=short", "-Ldependency=" + str(deps),
             "-Ldependency=" + str(opts.runtime)]
    overrides = {"auto_ui_runtime": opts.runtime / "libauto_ui_runtime.rlib"}
    if opts.host:
        overrides["auto_host_runtime"] = opts.host
    if opts.app == "jade" or opts.mode == "ac-static":
        overrides["autodown_core"] = opts.runtime / "libautodown_core.rlib"
    if opts.log_lib:
        overrides["log"] = opts.log_lib
    names = ("auto_host_runtime auto_media_core serde_json serde a2r_std once_cell reqwest "
             "tungstenite lazy_static tokio iced regex dirs auto_api_contract log rfd auto_val image sha2")
    for name in dict.fromkeys([*overrides, *names.split()]):
        lib = overrides.get(name)
        if not lib:
            (lib,) = deps.glob("lib" + name + "-*.rlib")
        if not lib.is_file():
            raise FileNotFoundError(lib)
        flags.extend(["--extern", name + "=" + str(lib)])
    flags.extend(["-Clinker=rust-lld.exe", "-Copt-level=s", "-Cstrip=symbols",
                  "-Ccodegen-units=8", "-Cembed-bitcode=no", "-Clink-arg=/STACK:268435456",
                  "-Clink-arg=" + str(res)])
    if opts.app == "jade":
        flags.extend(["-Clink-arg=/SUBSYSTEM:WINDOWS", "-Clink-arg=/ENTRY:mainCRTStartup"])
    if opts.mode == "ac-store":
        flags.append("-Clink-arg=" + str(opts.out / "events.obj"))
    paths = {p.parent for p in (opts.sdk / "build").glob("*/out/**/*.lib")}
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    paths.update(p.parent for p in cargo.glob("registry/src/*/windows_x86_64_msvc-*/lib/windows.*.lib"))
    return flags + ["-Lnative=" + str(p) for p in sorted(paths)]


def build(o):
    start = time.perf_counter()
    out = o.out
    if out.is_relative_to(o.root / ("auto-" + o.app)):
        raise ValueError("output must be outside the application checkout")
    if o.mode == "ac-store" and not (o.ac_surface and o.ac_bridge):
        raise ValueError("explicit interop requires --ac-surface and --ac-bridge")
    out.mkdir(parents=True)
    project, inputs = stage(o.root, out / "inputs", o.app)
    version = re.search(r'(?m)^version:\s*"([^"]+)"', (project / "pac.at").read_text("utf8"))[1]
    env = dict(os.environ, AUTO_UI_TOOL_BIN=str(o.ui_tool), AUTO_UI_ROOT=str(o.root / "auto-ui"),
               AUTO_LANG_ROOT=str(o.root / "auto-lang"), AUTO_WEB_ROOT=str(o.root / "auto-web"),
               AUTO_VM_MERGE="1", TEMP=str(out), TMP=str(out), CARGO_NET_OFFLINE="true",
               CARGO_MANIFEST_DIR=str(o.root / "auto-lang/crates/auto-lang"),
               RUST_MIN_STACK=str(128 << 20))
    gen = [str(o.auto), "gen", "-r", "rust", "-o", "generated"]
    with (out / "generate.log").open("wb") as log:
        subprocess.run(gen, cwd=project, env=env, stdout=log, stderr=subprocess.STDOUT, check=True)
    src = project / "generated/src/main.rs"
    source = src.read_text("utf8")
    static_args = []
    if o.mode == "ac-static":
        import static_editor
        if o.ac_receipt is None:
            o.ac_receipt = static_editor.compile_package(o, project, version, env)
        source, static_args = static_editor.link(o, project, source, inputs, version, controls(o.root, project, o.app))
    if o.mode == "ac-store":
        source = link_app_root(o.ac_surface, o.ac_bridge, out, controls(o.root, project, o.app),
                               source, allow_native=o.app == "jade")
    code = out / "native.rs"
    stage_native_modules(project, out)
    code.write_text(sync_entry(source, o.app), encoding="utf8")
    shutil.copyfile(o.icon, out / "app.ico")
    (out / "app.rc").write_text('1 ICON "app.ico"\n', encoding="ascii")
    subprocess.run([o.rc, "/nologo", "/fo", "app.res", "app.rc"], env=env, cwd=out, check=True)
    binary = out / "bin" / ("auto-" + o.app + ".exe")
    args = compiler_args(o, out / "app.res") + static_args + [str(code), "-o", str(binary)]
    (out / "args.json").write_text(json.dumps(args, indent=2), encoding="utf8")
    env.update(CARGO_MANIFEST_DIR=str(src.parents[1]), CARGO_PKG_VERSION=version)
    ready = time.perf_counter()
    if not o.emit_only:
        binary.parent.mkdir()
        with (out / "build.log").open("wb") as log:
            subprocess.run(args, env=env, cwd=out, stdout=log, stderr=subprocess.STDOUT, check=True)
    done = time.perf_counter()
    if any(digest(o.root / f) != h for f, h in inputs.items()):
        raise ValueError("application or package changed during build")
    recipe = dict(mode=o.mode, app=o.app, version=version, inputs=inputs, native_sha256=digest(code),
                  generate_ms=round((ready-start)*1000), generator=gen, emitter_sha256=digest(o.ui_tool))
    if static_args:
        recipe["static_sha256"] = {str(p): digest(p) for p in [
            o.ac_receipt, o.ac_surface, out/"surface.json", out/"link.rsp", *out.glob("*.rs")]}
    if not o.emit_only:
        recipe.update(compile_ms=round((done-start)*1000), rustc_ms=round((done-ready)*1000),
                      bytes=binary.stat().st_size, sha256=digest(binary))
    (out / "build.json").write_text(json.dumps(recipe, indent=2), encoding="utf8")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("app", choices=["edit", "jade"])
    p.add_argument("mode", choices=["a2r", "ac-store", "ac-static"])
    for opt in ("root", "sdk", "runtime", "auto", "ui-tool", "rc", "icon", "out"):
        p.add_argument("--" + opt, type=lambda s: Path(s).resolve(), required=True)
    for opt in ("ac-surface", "ac-bridge", "host", "log-lib", "ac-receipt", "ac-native", "support-dir"):
        p.add_argument("--" + opt, type=lambda s: Path(s).resolve())
    p.add_argument("--emit-only", action="store_true")
    options = p.parse_args()
    if bool(options.ac_native) != bool(options.support_dir) or (options.ac_native and options.ac_receipt):
        p.error("supply --ac-native and --support-dir together or use an existing --ac-receipt")
    actual = (bool(options.ac_surface), bool(options.ac_bridge), bool(options.ac_receipt or options.ac_native))
    if actual != {"a2r": (False, False, False), "ac-static": (True, False, True),
                  "ac-store": (True, True, False)}[options.mode]:
        p.error("ac-static needs --ac-surface with a compiler or receipt, ac-store needs --ac-surface and --ac-bridge")
    build(options)
