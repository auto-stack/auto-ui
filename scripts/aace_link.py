"""Build one standalone AutoUI window from the generated application module."""
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys


UI = Path(__file__).resolve().parents[1]
TEMPLATES = UI / "crates/auto-ui-runtime/examples/aace_hello_window"


def manifest(name, *, retained_grid=False, video=False, autodown=False, compact=False):
    features = []
    slim = compact and not video
    if slim:
        features.append("ui-slim")
    if retained_grid and not slim:
        features.append("aace-retained-grid")
    if video:
        features.append("mpv-widget")
    if autodown:
        features.append("autodown")
    if sys.platform.startswith("linux") and (
        os.environ.get("AUTO_UI_LINUX_X11") == "1"
        or (os.environ.get("DISPLAY") and not os.environ.get("WAYLAND_DISPLAY"))
    ):
        features.append("linux-x11")
    parts = []
    if slim:
        parts.append("default-features = false")
    if features:
        parts.append(f"features = {json.dumps(features)}")
    options = (", " + ", ".join(parts)) if parts else ""
    crates = json.dumps((UI / "crates").as_posix(), ensure_ascii=False)[1:-1]
    autodown_dep = ""
    if autodown:
        for base in (UI.parent, UI.parent.parent.parent):
            cand = base / "auto-down/autodown/packages/engine/rust"
            if (cand / "Cargo.toml").is_file():
                ad_path = json.dumps(cand.as_posix(), ensure_ascii=False)
                autodown_dep = f"\nautodown-core = {{ path = {ad_path} }}"
                break
    compact_profile = '''
[profile.compact]
inherits = "release"
opt-level = "s"
lto = "thin"
codegen-units = 1
panic = "abort"
strip = "symbols"
''' if compact else ""
    return f'''[workspace]
resolver = "2"

[package]
name = "{name}"
version = "0.1.0"
edition = "2021"

[dependencies]
auto-ui-runtime = {{ path = "{crates}/auto-ui-runtime"{options} }}
auto-ui-compiler = {{ path = "{crates}/auto-ui-compiler" }}{autodown_dep}
serde = {{ version = "1", features = ["derive"] }}
serde_json = {{ version = "1", features = ["preserve_order"] }}

[patch.crates-io]
iced_widget = {{ path = "{crates}/patches/iced_widget" }}
iced_wgpu = {{ path = "{crates}/patches/iced_wgpu" }}

[profile.dev]
debug = 0
incremental = false

[profile.dev.package.tiny-skia]
opt-level = 3

[profile.dev.package.tiny-skia-path]
opt-level = 3

[profile.dev.package.iced_tiny_skia]
opt-level = 3

[profile.dev.package.ace-syntax-runtime]
opt-level = 3

[profile.release]
opt-level = 2
strip = "symbols"
{compact_profile}'''


def _build(project, name, target, release, record, prefix, *, profile="standard"):
    cmd = ["cargo", "build", "--offline", "--jobs", "5", "--manifest-path",
           str(project / "Cargo.toml"), "--target-dir", str(target)]
    if release and profile == "compact":
        cmd.extend(["--profile", "compact"])
        profile_dir = "compact"
    elif release:
        cmd.append("--release")
        profile_dir = "release"
    else:
        profile_dir = "debug"
    (record / f"{prefix}command.json").write_text(
        json.dumps(dict(cwd=str(UI), argv=cmd), ensure_ascii=False, indent=2),
        encoding="utf-8")
    log = record / ("cargo-build.log" if prefix == "build-" else "palette-cargo.log")
    with log.open("wb") as stream:
        status = subprocess.run(cmd, cwd=UI, stdout=stream, stderr=subprocess.STDOUT)
    if status.returncode:
        raise ValueError(f"native Cargo build failed ({status.returncode}), see {log}")
    suffix = ".exe" if os.name == "nt" else ""
    return target / profile_dir / (name + suffix)


def _palettes(project, themes, target, release):
    # A separate host tool can reuse normal UI dependencies and the same
    # profile across applications without introducing build-dependencies.
    key = sha256(str(UI).encode() + (UI / "Cargo.lock").read_bytes()).hexdigest()[:16]
    name = "aace-palettes-" + key
    tool = target / name
    tool.mkdir(parents=True, exist_ok=True)
    path = json.dumps((TEMPLATES / "compile_themes.rs").as_posix(), ensure_ascii=False)
    spec = manifest(name) + f'\n[[bin]]\nname = "{name}"\npath = {path}\n'
    toml = tool / "Cargo.toml"
    if not toml.exists() or toml.read_text(encoding="utf-8") != spec:
        toml.write_text(spec, encoding="utf-8")
    if not (tool / "Cargo.lock").exists():
        shutil.copyfile(UI / "Cargo.lock", tool / "Cargo.lock")
    exe = _build(tool, name, target, release, project, "palette-")
    source = themes / "themes.at" if themes.is_dir() else themes
    args = [exe, source.resolve(strict=True), project / "src/palettes.json"]
    result = subprocess.run(args, cwd=UI, capture_output=True)
    if result.returncode:
        raise ValueError(f"palette compilation failed: {result.stderr.decode('utf-8', 'replace')}")


def link(out: Path, app_rs: str, themes: Path, target: Path,
         obj: Path | None = None, release: bool = False) -> Path:
    """Compile a generated app and return its standalone executable.

    Only Cargo's dependency cache is shared. A distinct package name prevents
    concurrent outputs from overwriting each other in the common target.
    """
    out, target = out.resolve(), target.resolve()
    project = out / "project"
    src = project / "src"
    src.mkdir(parents=True, exist_ok=False)
    name = "aace-ui-" + sha256(str(out).encode()).hexdigest()[:16]
    (project / "Cargo.toml").write_text(manifest(name), encoding="utf-8")
    # Seed the new project with the UI workspace's dependency versions. Cargo
    # prunes unrelated members and adds the newly generated root package.
    shutil.copyfile(UI / "Cargo.lock", project / "Cargo.lock")
    shutil.copyfile(TEMPLATES / "native.rs", src / "main.rs")
    shutil.copyfile(TEMPLATES / "window.rs", src / "window.rs")
    shutil.copyfile(TEMPLATES / "palette.rs", src / "palette.rs")
    _palettes(project, themes, target, release)
    (src / "app.rs").write_bytes(app_rs.encode("utf-8"))

    if obj is not None:
        path = obj.resolve(strict=True)
        if not path.is_file() or "\n" in str(path) or "\r" in str(path):
            raise ValueError(f"invalid object path: {path}")
        build = '''fn main() {
    let object = %s;
    println!("cargo:rerun-if-changed={}", object);
    println!("cargo:rustc-link-arg={}", object);
}
''' % json.dumps(path.as_posix(), ensure_ascii=False)
        (project / "build.rs").write_text(build, encoding="utf-8")

    exe = _build(project, name, target, release, project, "build-")
    result = out / "bin" / ("app" + exe.suffix)
    result.parent.mkdir(exist_ok=True)
    shutil.copy2(exe, result)
    return result
