"""Link the checked desktop widget with its AACE handler and helper module."""

from hashlib import sha256
import json
from pathlib import Path
import shutil

import aace_link
from aace_app_package import resolve_app
from aace_app_view import emit, quote


def _write_json(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def _project(folder, package, target, obj, release):
    """Share the existing offline runtime dependencies and theme compiler."""
    name = "aace-app-" + sha256(str(folder).encode()).hexdigest()[:16]
    host = aace_link.UI.parent / "auto-lang/crates/auto-host-runtime"
    manifest = aace_link.manifest(name, retained_grid=True) + f'''
[dependencies.auto-host-runtime]
path = {quote(host.as_posix())}

[dependencies.tempfile]
version = "3"
'''
    icon = Path(package["root"]) / "desktop/calculator.ico"
    steps = ['fn main() {', '    println!("cargo:rustc-link-arg=/STACK:67108864");']
    if icon.is_file():
        manifest += '\n[build-dependencies]\nembed-resource = "3"\n'
        shutil.copyfile(icon, folder / "app.ico")
        (folder / "app.rc").write_text('1 ICON "app.ico"\n', encoding="ascii")
        steps.extend(['    println!("cargo:rerun-if-changed=app.ico");',
                      '    println!("cargo:rerun-if-changed=app.rc");',
                      '    embed_resource::compile("app.rc", embed_resource::NONE)',
                      '        .manifest_required().expect("embed desktop icon");'])
    if obj is not None:
        path = obj.resolve(strict=True)
        if not path.is_file() or "\n" in str(path) or "\r" in str(path):
            raise ValueError(f"invalid object path: {path}")
        steps.extend([f'    let object = {quote(path.as_posix())};',
                      '    println!("cargo:rerun-if-changed={}", object);',
                      '    println!("cargo:rustc-link-arg={}", object);'])
    (folder / "build.rs").write_text("\n".join(steps + ["}", ""]), encoding="utf-8")
    (folder / "Cargo.toml").write_text(manifest, encoding="utf-8")
    shutil.copyfile(aace_link.UI / "Cargo.lock", folder / "Cargo.lock")
    shutil.copyfile(aace_link.TEMPLATES / "palette.rs", folder / "src/palette.rs")
    shutil.copyfile(Path(__file__).with_suffix(".rs"), folder / "src/main.rs")
    aace_link._palettes(folder, Path(package["themes"]["path"]), target, release)
    return aace_link._build(folder, name, target, release, folder, "build-")


def build(out: Path, project: Path, source: str, runtime_rs: str, target: Path,
          obj: Path | None = None, release: bool = True) -> Path:
    """Create an isolated Cargo project and an executable in out/bin.

    runtime_rs defines App::handle(AppMsg) and the checked module's functions.
    The window owns input routing and presentation. It neither parses handler
    bodies nor implements application functions.
    """
    package = resolve_app(project)
    if source.replace("\r\n", "\n") != Path(package["entry"]).read_text(encoding="utf-8"):
        raise ValueError("widget source does not match the selected package")
    component, inventory = emit(source, package)
    desktop = package["themes"]["desktop"]
    app = f'''
#[allow(unused_imports)]
use crate::{{storage_get, storage_set, clipboard_get, clipboard_set}};
pub const TITLE: &str = {quote(desktop.get("title", package["name"]))};
pub const VERSION: &str = {quote(package["version"])};
pub const WINDOW: &str = {quote(desktop.get("window", "fit"))};
{component}
'''
    out = out.resolve()
    folder = out / "project"
    src = folder / "src"
    src.mkdir(parents=True, exist_ok=False)
    (src / "app.rs").write_bytes((runtime_rs + "\n" + app).encode("utf-8"))
    _write_json(out / "view.json", inventory)
    exe = _project(folder, package, target.resolve(), obj, release)
    if package["package_sha256"] != resolve_app(project)["package_sha256"]:
        raise ValueError("desktop inputs changed during build")
    result = out / "bin" / ("auto-calc" + exe.suffix)
    result.parent.mkdir(exist_ok=True)
    shutil.copy2(exe, result)
    _write_json(out / "window-build.json", {
        "package_sha256": package["package_sha256"],
        "component_sha256": sha256(app.encode()).hexdigest(),
        "runtime_sha256": sha256(runtime_rs.encode()).hexdigest(),
        "object_sha256": sha256(obj.read_bytes()).hexdigest() if obj else None,
        "palettes_sha256": sha256((src / "palettes.json").read_bytes()).hexdigest(),
        "icon_sha256": sha256((folder / "app.ico").read_bytes()).hexdigest() if (folder / "app.ico").is_file() else None,
        "release": release,
        "path": str(result),
        "executable_sha256": sha256(result.read_bytes()).hexdigest(),
    })
    return result
