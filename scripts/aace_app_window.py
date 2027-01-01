"""Link the checked desktop widget with its AACE handler and helper module."""

from hashlib import sha256
import json
import os
from pathlib import Path
import re
import shutil

import aace_link
from aace_app_package import resolve_app
from aace_app_view import emit, quote


def _write_json(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def _product_calc(package):
    declarations = {d["name"] for m in package["modules"].values() for d in m["declarations"]}
    return package["name"] == "calculator" and {
        "p64_eval_expr", "eval_err_msg_lang", "append_op"
    }.issubset(declarations)


def package_id(package):
    """Use one safe name for the executable and its private desktop state."""
    name = package["name"]
    if not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_-]*", name):
        raise ValueError(f"invalid desktop package name {name!r}")
    if name == "calculator" and ("modules" not in package or _product_calc(package)):
        return "auto-calc"
    return "auto-" + name.removeprefix("auto-")


def _desktop_code(package, *, video=False):
    # Standalone projects and offline performance probes copy main.rs.
    calc = _product_calc(package)
    base = Path(__file__).with_suffix(".rs")
    checks = base.with_name("aace_calc_checks.rs" if calc else "aace_window_checks.rs")
    code = base.read_bytes() + b"\n" + checks.read_bytes()
    if video:
        code += b"\n" + base.with_name("aace_video_probe.rs").read_bytes()
    return code


def _project(folder, package, target, obj, release, *, video=False, autodown=False, stage_only=False, profile="standard"):
    """Share the existing offline runtime dependencies and theme compiler."""
    name = "aace-app-" + sha256(str(folder).encode()).hexdigest()[:16]
    host = aace_link.UI.parent / "auto-lang/crates/auto-host-runtime"
    native_std = aace_link.UI.parent / "auto-lang/crates/auto-native-std"
    manifest = aace_link.manifest(name, retained_grid=True, video=video, autodown=autodown,
                                  compact=(profile == "compact")) + f'''
[dependencies.auto-host-runtime]
path = {quote(host.as_posix())}

[dependencies.auto-native-std]
path = {quote(native_std.as_posix())}

[dependencies.tempfile]
version = "3"
'''
    if package.get("rust_sidecars"):
        extra = []
        seen_deps = set()
        for dname, dspec in package.get("rust_sidecar_deps", []):
            if dname in seen_deps:
                continue
            seen_deps.add(dname)
            if f"{dname} =" in manifest or f"[dependencies.{dname}]" in manifest:
                continue
            if os.name != "nt" and dname == "windows":
                stub_dir = folder / "windows_stub"
                (stub_dir / "src").mkdir(parents=True, exist_ok=True)
                (stub_dir / "Cargo.toml").write_text(
                    '[package]\nname = "windows"\nversion = "0.58.0"\nedition = "2021"\n',
                    encoding="utf-8",
                )
                (stub_dir / "src/lib.rs").write_text(
                    '''#![allow(non_snake_case, dead_code, unused_variables)]
pub mod core {
    #[derive(Debug, Clone)]
    pub struct Error(pub &'static str);
    impl std::fmt::Display for Error {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(self.0) }
    }
    impl std::error::Error for Error {}
    pub type Result<T> = std::result::Result<T, Error>;
    #[derive(Debug, Clone, Default)]
    pub struct HSTRING(pub String);
    impl HSTRING {
        pub fn to_string_lossy(&self) -> String { self.0.clone() }
    }
    impl From<&str> for HSTRING {
        fn from(s: &str) -> Self { Self(s.to_owned()) }
    }
}
pub mod Storage {
    pub mod Streams {
        use crate::core::{Error, Result};
        pub struct InputStream;
        pub struct AsyncOp<T>(std::marker::PhantomData<T>);
        impl<T> AsyncOp<T> {
            pub fn get(&self) -> Result<T> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
        }
        pub struct DataReader;
        impl DataReader {
            pub fn CreateDataReader(_s: &InputStream) -> Result<Self> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn LoadAsync(&self, _n: u32) -> Result<AsyncOp<u32>> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn ReadBytes(&self, _b: &mut [u8]) -> Result<()> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
        }
    }
}
pub mod Media {
    pub mod Devices {
        use crate::core::{Error, HSTRING, Result};
        pub enum AudioDeviceRole { Default }
        pub struct MediaDevice;
        impl MediaDevice {
            pub fn GetDefaultAudioRenderId(_r: AudioDeviceRole) -> Result<HSTRING> {
                Err(Error("windows WinRT API unavailable on non-Windows host"))
            }
        }
    }
    pub mod SpeechSynthesis {
        use crate::core::{Error, HSTRING, Result};
        use crate::Storage::Streams::{AsyncOp, InputStream};
        #[derive(Clone, Copy)]
        pub enum VoiceGender { Male, Female }
        #[derive(Clone)]
        pub struct VoiceInformation;
        impl VoiceInformation {
            pub fn Id(&self) -> Result<HSTRING> { Ok(HSTRING::default()) }
            pub fn DisplayName(&self) -> Result<HSTRING> { Ok(HSTRING::default()) }
            pub fn Language(&self) -> Result<HSTRING> { Ok(HSTRING::default()) }
            pub fn Gender(&self) -> Result<VoiceGender> { Ok(VoiceGender::Male) }
        }
        pub struct SpeechSynthesizerOptions;
        impl SpeechSynthesizerOptions {
            pub fn SetSpeakingRate(&self, _r: f64) -> Result<()> { Ok(()) }
        }
        pub struct SpeechSynthesisStream;
        impl SpeechSynthesisStream {
            pub fn Size(&self) -> Result<u64> { Ok(0) }
            pub fn GetInputStreamAt(&self, _o: u64) -> Result<InputStream> { Ok(InputStream) }
        }
        pub struct SpeechSynthesizer;
        impl SpeechSynthesizer {
            pub fn new() -> Result<Self> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn DefaultVoice() -> Result<VoiceInformation> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn AllVoices() -> Result<Vec<VoiceInformation>> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn SetVoice(&self, _v: &VoiceInformation) -> Result<()> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn Options(&self) -> Result<SpeechSynthesizerOptions> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn SynthesizeTextToStreamAsync(&self, _t: &HSTRING) -> Result<AsyncOp<SpeechSynthesisStream>> {
                Err(Error("windows WinRT API unavailable on non-Windows host"))
            }
        }
    }
}
''',
                    encoding="utf-8",
                )
                extra.append('windows = { path = "windows_stub" }')
                continue
            extra.append(f"{dname} = {dspec}")
        if "tokio" not in seen_deps and "tokio =" not in manifest and "[dependencies.tokio]" not in manifest:
            extra.append('tokio = { version = "1", features = ["rt", "rt-multi-thread"] }')
        if extra:
            manifest = manifest.replace("[dependencies]\n", "[dependencies]\n" + "\n".join(extra) + "\n", 1)
    icon = Path(package["root"]) / "desktop/calculator.ico"
    steps = [
        'fn main() {',
        '    if cfg!(target_env = "msvc") {',
        '        println!("cargo:rustc-link-arg=/STACK:67108864");',
        '    } else if cfg!(target_os = "linux") {',
        '        println!("cargo:rustc-link-arg=-Wl,-z,stack-size=67108864");',
        '    }',
    ]
    if os.name == "nt" and icon.is_file():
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
        if os.name == "nt":
            steps.extend([f'    let object = {quote(path.as_posix())};',
                          '    println!("cargo:rerun-if-changed={}", object);',
                          '    println!("cargo:rustc-link-arg={}", object);'])
        else:
            stem = path.stem.removeprefix("lib")
            steps.extend([f'    let object = {quote(path.as_posix())};',
                          '    println!("cargo:rerun-if-changed={}", object);',
                          f'    println!("cargo:rustc-link-search=native={path.parent.as_posix()}");',
                          f'    println!("cargo:rustc-link-lib=static={stem}");'])
    (folder / "build.rs").write_text("\n".join(steps + ["}", ""]), encoding="utf-8")
    (folder / "Cargo.toml").write_text(manifest, encoding="utf-8")
    shutil.copyfile(aace_link.UI / "Cargo.lock", folder / "Cargo.lock")
    shutil.copyfile(aace_link.TEMPLATES / "palette.rs", folder / "src/palette.rs")
    sidecar_mods = b""
    for sc_name, sc_info in sorted(package.get("rust_sidecars", {}).items()):
        shutil.copyfile(Path(sc_info["path"]), folder / "src" / f"{sc_name}.rs")
        sidecar_mods += f"\nmod {sc_name};\n".encode("utf-8")
    (folder / "src/main.rs").write_bytes(_desktop_code(package, video=video) + sidecar_mods)
    aace_link._palettes(folder, Path(package["themes"]["path"]), target, release)
    if stage_only:
        return {
            "crate_name": name,
            "manifest_path": str((folder / "Cargo.toml").resolve()),
            "bin_name": name + (".exe" if os.name == "nt" else ""),
            "release": release,
            "profile": profile,
        }
    return aace_link._build(folder, name, target, release, folder, "build-", profile=profile)


def build(out: Path, project: Path, source: str, runtime_rs: str, target: Path,
          obj: Path | None = None, release: bool = True, *,
          stage_only: bool = False, async_reads: dict | None = None,
          profile: str = "standard"):
    """Create an isolated Cargo project and (unless stage_only) build out/bin executable.

    runtime_rs defines App::handle(AppMsg) and the checked module's functions.
    The window owns input routing and presentation. It neither parses handler
    bodies nor implements application functions.
    """
    package = resolve_app(project)
    if source.replace("\r\n", "\n") != Path(package["entry"]).read_text(encoding="utf-8"):
        raise ValueError("widget source does not match the selected package")
    name = package_id(package)
    if package.get("store"):
        from aace_store_compile import emit_store
        component, inventory = emit_store(source, package, async_reads=async_reads)
    else:
        component, inventory = emit(source, package)
    desktop = package["themes"]["desktop"]
    # Empty means the normal desktop size. Only explicit "fit" uses a compact card.
    app = f'''
#[allow(unused_imports)]
use crate::{{storage_get, storage_set, clipboard_get, clipboard_set}};
pub const PACKAGE_ID: &str = {quote(name)};
pub const TITLE: &str = {quote(desktop.get("title", package["name"]))};
pub const VERSION: &str = {quote(package["version"])};
pub const WINDOW: &str = {quote(desktop.get("window", ""))};
{component}
'''
    out = out.resolve()
    folder = out / "project"
    src = folder / "src"
    src.mkdir(parents=True, exist_ok=False)
    (src / "app.rs").write_bytes((runtime_rs + "\n" + app).encode("utf-8"))
    _write_json(out / "view.json", inventory)
    built = _project(folder, package, target.resolve(), obj, release,
                     video=bool(inventory["controls"].get("video")),
                     autodown=bool(inventory["controls"].get("autodown")
                                   or inventory["controls"].get("autodown_editor")),
                     stage_only=stage_only, profile=profile)
    if package["package_sha256"] != resolve_app(project)["package_sha256"]:
        raise ValueError("desktop inputs changed during build")
    if stage_only:
        built["package_id"] = name
        built["package_sha256"] = package["package_sha256"]
        return built
    exe = built
    result = out / "bin" / (name + exe.suffix)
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
        "profile": profile,
        "path": str(result),
        "executable_sha256": sha256(result.read_bytes()).hexdigest(),
    })
    return result
