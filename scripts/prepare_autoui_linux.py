#!/usr/bin/env python3
"""Cross-compile auto-ui-tool and auto (core) via Zig for Aunix NixOS.

Supports both:
- Legacy Windows workflow (`--zig`, `--sysroot`, optional `--host`).
- Spark X1+X2 offline workflow (`--toolchain`, `--sdk-sha256`, `--zig`, `--sysroot`).
"""

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import time

TARGET = "x86_64-unknown-linux-gnu"
ZIG_TARGET = "x86_64-linux-gnu.2.42"
DEFAULT_ZIG = Path(r"D:\soft\zig\zig.exe")
DEFAULT_HOST = "visus@192.168.29.131"
FORBIDDEN_X11_NEEDED = ("libX11", "libxcb", "xkbcommon-x11")

FIXTURE_DIRS = (
    "examples/ui/024-charts",
    "examples/chart-widgets-demo",
    "examples/chart-widgets-narrow",
    "examples/chart-widgets-scatter",
    "examples/chart-widgets-histogram",
    "examples/chart-widgets-sparkline",
    "examples/chart-widgets-combo",
    "examples/chart-widgets-heatmap",
    "examples/chart-widgets-receipt-matrix",
    "examples/chart-widgets-autocharts",
    "examples/map-chart-demo",
    "examples/map-chart-narrow",
    "examples/file-dialog",
    "packages/chart-widgets",
    "packages/map-view",
    "packages/map-chart",
    "packages/themes",
    "examples/ui/stylekit",
    "packages/file-dialog",
    "packages/pagination",
)

CHECKED_AV_FIXTURE_DIRS = (
    "examples/ui/ace-node-counter",
    "examples/ui/002-counter",
    "packages/themes",
    "examples/ui/stylekit",
)

IGNORE_NAMES = {
    "gen",
    "node_modules",
    "dist",
    "target",
    ".git",
    ".am",
    "tmp",
    ".auto_cache",
    "build",
    "deps",
    "__pycache__",
}


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def check_elf_x86_64(path: Path):
    data = path.read_bytes()[:20]
    if len(data) < 20 or data[:4] != b"\x7fELF":
        raise ValueError(f"Not an ELF binary: {path}")
    ei_class, ei_data = data[4], data[5]
    e_machine = struct.unpack_from("<H", data, 18)[0]
    if ei_class != 2 or ei_data != 1 or e_machine != 0x3E:
        raise ValueError(
            f"Unexpected ELF header for {path}: class={ei_class} data={ei_data} machine=0x{e_machine:x}"
        )


def _load_module(name: str, path: Path):
    if not path.is_file():
        raise FileNotFoundError(f"Required helper module not found: {path}")
    existing = sys.modules.get(name)
    if existing is not None and getattr(existing, "__file__", None):
        if Path(existing.__file__).resolve() == path.resolve():
            return existing
    spec = importlib.util.spec_from_file_location(name, str(path))
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Failed to load Python module spec from {path}")
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


def _load_aunix_sdk():
    sdk_path = Path(__file__).resolve().parent / "aunix_sdk.py"
    return _load_module("aunix_sdk", sdk_path)


def _find_sibling_aunix_cross(ui_root: Path) -> Path:
    candidates = []
    env_lang = os.environ.get("AUTO_LANG_ROOT")
    if env_lang:
        candidates.append(Path(env_lang) / "scripts" / "aunix_cross.py")
    candidates.append(ui_root.parent / "auto-lang" / "scripts" / "aunix_cross.py")
    for c in candidates:
        if c.is_file():
            return c
    raise FileNotFoundError(
        "Missing sibling auto-lang/scripts/aunix_cross.py (checked AUTO_LANG_ROOT and ../auto-lang)"
    )


def _is_relative_to(child: Path, parent: Path) -> bool:
    try:
        child.relative_to(parent)
        return True
    except ValueError:
        return False


def _parse_max_glibc(ver_str) -> tuple[int, ...] | None:
    if not ver_str:
        return None
    nums = re.findall(r"\d+", str(ver_str))
    return tuple(int(n) for n in nums) if nums else None


def validate_output_paths(out_dir: Path, work_dir: Path, ws_root: Path) -> None:
    """Reject filesystem root, workspace root, overlapping dirs, and symlinks."""
    for label, p in (("out", out_dir), ("work", work_dir)):
        if p.is_symlink():
            raise ValueError(f"{label} directory must not be a symlink: {p}")
    out_r = out_dir.resolve()
    work_r = work_dir.resolve()
    ws_r = ws_root.resolve()
    for label, r in (("out", out_r), ("work", work_r)):
        if r == r.parent:
            raise ValueError(f"{label} directory must not be filesystem root: {r}")
        if r == ws_r:
            raise ValueError(f"{label} directory must not equal workspace root: {r}")
    if out_r == work_r or _is_relative_to(out_r, work_r) or _is_relative_to(work_r, out_r):
        raise ValueError(f"out ({out_r}) and work ({work_r}) must not be equal or nested")


def resolve_cross_env(
    ui_root: Path,
    zig: Path,
    work_dir: Path,
    sysroot: Path,
    *,
    toolchain: Path | None = None,
    sdk_sha256: str | None = None,
) -> tuple[dict[str, str], dict]:
    """Resolve target cross-compilation env via X1+X2 (or legacy Windows path)."""
    use_x1x2 = bool(toolchain or sdk_sha256 or os.name != "nt")
    if use_x1x2:
        if not toolchain or not sdk_sha256:
            raise ValueError(
                "Both --toolchain and --sdk-sha256 are required on non-Windows hosts (or when either is given)"
            )
        cross_mod = _load_module("aunix_cross_tools", _find_sibling_aunix_cross(ui_root))
        sdk_mod = _load_aunix_sdk()
        cross_bundle = cross_mod.target_env(toolchain, zig)
        sdk_bundle = sdk_mod.target_env(sysroot, sdk_sha256)
        extra = {
            "CRATE_CC_NO_DEFAULTS": "1",
            "CFLAGS_x86_64_unknown_linux_gnu": "-fPIC",
            "CXXFLAGS_x86_64_unknown_linux_gnu": "-fPIC",
        }
        env = cross_mod.merge_env(
            os.environ,
            cross_bundle["env"],
            sdk_bundle["env"],
            extra,
            unset=cross_bundle["unset"],
        )
        linker = env.get("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER")
        if not linker:
            raise RuntimeError("X1 toolchain env did not provide CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER")
        meta = {
            "mode": "x1x2",
            "toolchain_fingerprint": cross_bundle["fingerprint"],
            "sdk_manifest_sha256": sdk_bundle["manifest_sha256"],
            "linker": linker,
            "cross_mod": cross_mod,
        }
        return env, meta

    env = cross_env(zig, work_dir, sysroot)
    return env, {
        "mode": "legacy-windows",
        "toolchain_fingerprint": None,
        "sdk_manifest_sha256": None,
        "linker": str(work_dir.resolve() / "zig-ld.cmd"),
        "cross_mod": None,
    }


def verify_target_elf(path: Path, cross_mod=None) -> dict:
    """Verify ELF64 x86-64, zero X11 NEEDED, and max_glibc <= 2.42."""
    check_elf_x86_64(path)
    if cross_mod is None:
        return {"path": str(path), "arch": "x86_64"}
    info = cross_mod.verify_x86_64_elf(path)
    bad = [n for n in info.get("needed", []) if any(f.lower() in n.lower() for f in FORBIDDEN_X11_NEEDED)]
    if bad:
        raise RuntimeError(f"Forbidden X11 NEEDED in {path}: {bad}")
    mg = _parse_max_glibc(info.get("max_glibc_version"))
    if mg is not None and mg > (2, 42):
        raise RuntimeError(f"Binary {path} requires glibc {info.get('max_glibc_version')} (> 2.42)")
    return info


def verify_ui980_bundle(ui980_root: Path, expected_rustc_identity: str, cross_mod=None) -> dict:
    """Verify prebuilt ui980 cdylib, staticlib members, and f0-build-stamp rustc identity."""
    out_dir = ui980_root / "out"
    cdylib = out_dir / "libf0_text_provider.so"
    staticlib = out_dir / "libf0_text_provider.a"
    stamp_path = out_dir / "f0-build-stamp.txt"
    for p in (cdylib, staticlib, stamp_path):
        if not p.is_file():
            raise FileNotFoundError(f"Missing prepared ui980 artifact: {p}")
    lines = [ln.strip() for ln in stamp_path.read_text(encoding="utf-8").splitlines() if ln.strip()]
    if len(lines) < 3:
        raise ValueError(f"Malformed ui980 stamp at {stamp_path}: expected 3 lines, got {len(lines)}")
    provider_digest, shim_digest, stamp_rustc = lines[0], lines[1], lines[2]
    if stamp_rustc != expected_rustc_identity.strip():
        raise ValueError(
            f"ui980 rustc identity mismatch: stamp={stamp_rustc!r} != expected={expected_rustc_identity.strip()!r}"
        )
    cdylib_info = verify_target_elf(cdylib, cross_mod=cross_mod)
    members = []
    if cross_mod is not None and hasattr(cross_mod, "inspect_ar_archive"):
        members = cross_mod.inspect_ar_archive(staticlib)
        if not members:
            raise RuntimeError(f"ui980 staticlib archive has no ELF members: {staticlib}")
        bad_m = [m for m in members if m.get("e_machine") != 62]
        if bad_m:
            raise RuntimeError(f"ui980 staticlib contains non-x86_64 members: {bad_m}")
    return {
        "cdylib_rel": cdylib.relative_to(ui980_root.parent).as_posix(),
        "staticlib_rel": staticlib.relative_to(ui980_root.parent).as_posix(),
        "stamp_rel": stamp_path.relative_to(ui980_root.parent).as_posix(),
        "cdylib_sha256": sha256_file(cdylib),
        "staticlib_sha256": sha256_file(staticlib),
        "staticlib_member_count": len(members),
        "provider_digest": provider_digest,
        "shim_digest": shim_digest,
        "rustc_identity": stamp_rustc,
        "cdylib_elf": cdylib_info,
    }


def ensure_openssl_sysroot(
    sysroot: Path,
    host: str,
    *,
    sdk_sha256: str | None = None,
    offline: bool | None = None,
    expected_generation: str | None = None,
) -> dict:
    """Resolve/verify OpenSSL sysroot.

    Offline mode (default when `sdk_sha256` is supplied or host OS is not Windows)
    verifies `sysroot-manifest.json` against `--sdk-sha256` via `aunix_sdk.verify_sysroot`
    and never invokes `ssh`, `scp`, or legacy `plan-153` caches.
    Legacy Windows controlled SSH mode preserves 2-arg behavior when `offline=False`.
    """
    use_offline = (sdk_sha256 is not None or os.name != "nt") if offline is None else offline
    if use_offline:
        if not sdk_sha256:
            raise RuntimeError(
                f"Offline OpenSSL sysroot verification at {sysroot} requires --sdk-sha256 <HEX>. "
                f"Import approved Aunix SDK first via: "
                f"`python3 -B scripts/aunix_sdk.py import --source <SDK_SOURCE> --out {sysroot}` "
                f"and pass the resulting manifest SHA-256 via --sdk-sha256."
            )
        sdk_mod = _load_aunix_sdk()
        verified = sdk_mod.verify_sysroot(
            sysroot,
            sdk_sha256,
            expected_generation=expected_generation,
        )
        return verified["manifest"]

    meta_file = sysroot / "sysroot-manifest.json"
    inc_dir = sysroot / "include"
    lib_dir = sysroot / "lib"
    if (
        meta_file.is_file()
        and (inc_dir / "openssl" / "ssl.h").is_file()
        and (lib_dir / "libssl.so").is_file()
        and (lib_dir / "libcrypto.so").is_file()
    ):
        return json.loads(meta_file.read_text(encoding="utf-8"))

    sysroot.mkdir(parents=True, exist_ok=True)
    probe = subprocess.check_output(
        [
            "ssh",
            "-o",
            "BatchMode=yes",
            host,
            "ls -d /nix/store/*openssl*-dev/include | head -n1; "
            "readlink -f /run/current-system/sw/share/nix-ld/lib/libssl.so; "
            "readlink -f /run/current-system/sw/share/nix-ld/lib/libcrypto.so",
        ],
        text=True,
    ).splitlines()
    if len(probe) < 3 or not probe[0].strip():
        raise RuntimeError(f"Failed to locate OpenSSL dev/lib on {host}: {probe}")
    remote_inc, remote_ssl, remote_crypto = probe[0].strip(), probe[1].strip(), probe[2].strip()

    if inc_dir.exists():
        shutil.rmtree(inc_dir)
    if lib_dir.exists():
        shutil.rmtree(lib_dir)
    inc_dir.mkdir(parents=True)
    lib_dir.mkdir(parents=True)

    subprocess.run(["scp", "-q", "-r", f"{host}:{remote_inc}/openssl", str(inc_dir / "openssl")], check=True)
    subprocess.run(["scp", "-q", f"{host}:{remote_ssl}", str(lib_dir / "libssl.so.3")], check=True)
    subprocess.run(["scp", "-q", f"{host}:{remote_crypto}", str(lib_dir / "libcrypto.so.3")], check=True)
    # Create unversioned .so copies for the linker (-lssl -lcrypto)
    shutil.copyfile(lib_dir / "libssl.so.3", lib_dir / "libssl.so")
    shutil.copyfile(lib_dir / "libcrypto.so.3", lib_dir / "libcrypto.so")

    meta = {
        "host": host,
        "remote_include": remote_inc,
        "remote_libssl": remote_ssl,
        "remote_libcrypto": remote_crypto,
        "libssl_sha256": sha256_file(lib_dir / "libssl.so.3"),
        "libcrypto_sha256": sha256_file(lib_dir / "libcrypto.so.3"),
        "ssl_h_sha256": sha256_file(inc_dir / "openssl" / "ssl.h"),
    }
    meta_file.write_text(json.dumps(meta, indent=2), encoding="utf-8")
    return meta


def cross_env(zig: Path, work: Path, sysroot: Path) -> dict:
    work.mkdir(parents=True, exist_ok=True)
    cc = work / "zig-cc.cmd"
    cxx = work / "zig-cxx.cmd"
    ar = work / "zig-ar.cmd"
    ld_py = work / "zig_ld.py"
    ld_cmd = work / "zig-ld.cmd"
    cc.write_text(f'@"{zig}" cc -target {ZIG_TARGET} %*\n', encoding="ascii")
    cxx.write_text(f'@"{zig}" c++ -target {ZIG_TARGET} %*\n', encoding="ascii")
    ar.write_text(f'@"{zig}" ar %*\n', encoding="ascii")
    ld_py.write_text(
        f"""import pathlib, subprocess, sys
zig = {str(zig)!r}
target = {ZIG_TARGET!r}
args = []
for a in sys.argv[1:]:
    if a.startswith('/STACK:'):
        continue
    if a.startswith('@'):
        rf = pathlib.Path(a[1:])
        lines = [l for l in rf.read_text(encoding='utf-8', errors='replace').splitlines() if not l.strip().strip('"').startswith('/STACK:')]
        rf.write_text('\\n'.join(lines) + '\\n', encoding='utf-8')
    args.append(a)
raise SystemExit(subprocess.call([zig, 'cc', '-target', target, *args]))
""",
        encoding="utf-8",
    )
    ld_cmd.write_text(f'@"{sys.executable}" -B "{ld_py}" %*\n', encoding="ascii")

    env = dict(os.environ)
    for k in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"):
        env.pop(k, None)
    env.update(
        {
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER": str(ld_cmd),
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS": "-C linker-flavor=gcc",
            "CC_x86_64_unknown_linux_gnu": str(cc),
            "CXX_x86_64_unknown_linux_gnu": str(cxx),
            "AR_x86_64_unknown_linux_gnu": str(ar),
            "CRATE_CC_NO_DEFAULTS": "1",
            "CFLAGS_x86_64_unknown_linux_gnu": "-fPIC",
            "CXXFLAGS_x86_64_unknown_linux_gnu": "-fPIC",
            "OPENSSL_INCLUDE_DIR": str(sysroot / "include"),
            "OPENSSL_LIB_DIR": str(sysroot / "lib"),
            "OPENSSL_NO_VENDOR": "1",
            "ZIG_GLOBAL_CACHE_DIR": str(work / "zig-cache"),
            "ZIG_LOCAL_CACHE_DIR": str(work / "zig-local"),
        }
    )
    return env


def cargo_build_bin(cwd: Path, args: list[str], bin_name: str, env: dict, target_dir: Path, *, locked: bool = True) -> Path:
    lock_flag = "--locked" if locked else "--offline"
    cmd = ["cargo", "build", lock_flag, "--release", "--target", TARGET, "--target-dir", str(target_dir), *args, "--message-format=json"]
    proc = subprocess.run(cmd, cwd=str(cwd), env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if proc.returncode != 0:
        rendered = []
        for line in proc.stdout.splitlines():
            if line.startswith("{"):
                try:
                    row = json.loads(line)
                    if row.get("reason") == "compiler-message" and row.get("message", {}).get("level") == "error":
                        rendered.append(row["message"].get("rendered", ""))
                except json.JSONDecodeError:
                    pass
        err_detail = "\n".join(rendered[-10:]) or proc.stdout[-2000:]
        raise RuntimeError(f"cargo build failed in {cwd}:\n{proc.stderr}\n{err_detail}")
    exes = []
    target_arch_root = (target_dir / TARGET).resolve()
    for line in proc.stdout.splitlines():
        if not line.startswith("{"):
            continue
        row = json.loads(line)
        if (
            row.get("reason") == "compiler-artifact"
            and row.get("executable")
            and row["target"]["name"] == bin_name
            and "bin" in row["target"].get("kind", [])
        ):
            p = Path(row["executable"]).resolve()
            if p.is_file() and _is_relative_to(p, target_arch_root):
                exes.append(p)
    if len(exes) != 1:
        raise RuntimeError(f"Expected 1 executable for {bin_name} under {target_arch_root}, got {exes}")
    return exes[0]


def copy_filtered(src: Path, dst: Path):
    shutil.copytree(src, dst, ignore=shutil.ignore_patterns(*IGNORE_NAMES), dirs_exist_ok=True)


def git_rev(repo: Path) -> str:
    return subprocess.check_output(["git", "-C", str(repo), "rev-parse", "HEAD"], text=True).strip()


def _resolve_man_root(ui_root: Path, man_root: Path | None) -> Path:
    if man_root is not None:
        cand = man_root.resolve()
        if not (cand / "Cargo.toml").is_file():
            raise FileNotFoundError(f"Explicit --man-root missing Cargo.toml: {cand}")
        return cand
    cand = ui_root.parent / "auto-man"
    if (cand / "Cargo.toml").is_file():
        return cand.resolve()
    raise RuntimeError(
        f"Missing sibling auto-man repo at {cand} (refusing uncontrolled ancestor search; pass --man-root)"
    )


def _clean_host_env() -> dict[str, str]:
    env = dict(os.environ)
    for k in (
        "CARGO_BUILD_TARGET",
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
        "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER",
        "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS",
        "CC_x86_64_unknown_linux_gnu",
        "CXX_x86_64_unknown_linux_gnu",
        "AR_x86_64_unknown_linux_gnu",
        "OPENSSL_INCLUDE_DIR",
        "OPENSSL_LIB_DIR",
        "OPENSSL_NO_VENDOR",
    ):
        env.pop(k, None)
    return env


def _build_host_prepare_ui980(ui_root: Path, host_target_dir: Path, host_env: dict[str, str]) -> Path:
    host_target_dir.mkdir(parents=True, exist_ok=True)
    cmd = [
        "cargo",
        "build",
        "--locked",
        "--release",
        "-p",
        "auto-ui-runtime",
        "--features",
        "ace-bridge",
        "--example",
        "prepare_ui980_target",
        "--target-dir",
        str(host_target_dir),
        "--message-format=json",
    ]
    proc = subprocess.run(cmd, cwd=str(ui_root), env=host_env, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if proc.returncode != 0:
        raise RuntimeError(f"Failed to build host prepare_ui980_target:\n{proc.stderr}\n{proc.stdout[-2000:]}")
    exes = []
    root = host_target_dir.resolve()
    for line in proc.stdout.splitlines():
        if not line.startswith("{"):
            continue
        row = json.loads(line)
        if (
            row.get("reason") == "compiler-artifact"
            and row.get("executable")
            and row.get("target", {}).get("name") == "prepare_ui980_target"
            and "example" in row.get("target", {}).get("kind", [])
        ):
            p = Path(row["executable"]).resolve()
            if p.is_file() and _is_relative_to(p, root):
                exes.append(p)
    if len(exes) != 1:
        raise RuntimeError(f"Expected 1 prepare_ui980_target example under {root}, got {exes}")
    return exes[0]


def prepare_tools_bundle(
    *,
    ui_root: Path,
    out_dir: Path,
    work_dir: Path,
    zig: Path,
    sysroot: Path,
    host: str = DEFAULT_HOST,
    toolchain: Path | None = None,
    sdk_sha256: str | None = None,
    offline_sdk: bool = False,
    checked_av: bool = False,
    target_dir: Path | None = None,
    man_target_dir: Path | None = None,
    host_target_dir: Path | None = None,
    man_root: Path | None = None,
    expected_man_rev: str | None = None,
) -> dict:
    """Build and package a verified x86-64 Aunix tools bundle (normal or checked-av)."""
    validate_output_paths(out_dir, work_dir, ui_root)
    man_dir = _resolve_man_root(ui_root, man_root)
    man_rev = git_rev(man_dir)
    if expected_man_rev and man_rev != expected_man_rev:
        raise RuntimeError(f"auto-man rev mismatch: expected {expected_man_rev}, got {man_rev}")

    t0 = time.monotonic()
    stage_times: dict[str, float] = {}

    t_env = time.monotonic()
    sysroot_meta = ensure_openssl_sysroot(
        sysroot,
        host,
        sdk_sha256=sdk_sha256,
        offline=(True if (offline_sdk or toolchain or os.name != "nt") else None),
    )
    env, env_meta = resolve_cross_env(
        ui_root,
        zig,
        work_dir,
        sysroot,
        toolchain=toolchain,
        sdk_sha256=sdk_sha256,
    )
    stage_times["env_verify_s"] = round(time.monotonic() - t_env, 3)

    if checked_av:
        ui_tool_args = ["-p", "auto-ui-tools", "--bin", "auto-ui-tool"]
        tools_features = "default (ace-vue / ace-bridge enabled on Linux)"
        plan_label = "PLAN-266"
        fixture_dirs = CHECKED_AV_FIXTURE_DIRS
    else:
        ui_tool_args = ["-p", "auto-ui-tools", "--no-default-features", "--bin", "auto-ui-tool"]
        tools_features = "--no-default-features (pure Wayland; ace-vue omitted)"
        plan_label = "PLAN-266"
        fixture_dirs = FIXTURE_DIRS

    ui_target = (target_dir or (work_dir / ("target-ui-checked-av" if checked_av else "target-ui-normal"))).resolve()
    man_target = (man_target_dir or (work_dir / "target-man")).resolve()
    host_target = (host_target_dir or (work_dir / "host-tool")).resolve()

    t_ui = time.monotonic()
    ui_tool_exe = cargo_build_bin(ui_root, ui_tool_args, "auto-ui-tool", env, ui_target, locked=True)
    ui_tool_elf = verify_target_elf(ui_tool_exe, cross_mod=env_meta["cross_mod"])
    stage_times["build_auto_ui_tool_s"] = round(time.monotonic() - t_ui, 3)

    t_man = time.monotonic()
    auto_exe = cargo_build_bin(
        man_dir, ["-p", "auto", "--no-default-features", "--features", "core"], "auto", env, man_target, locked=True
    )
    auto_elf = verify_target_elf(auto_exe, cross_mod=env_meta["cross_mod"])
    stage_times["build_auto_man_s"] = round(time.monotonic() - t_man, 3)

    bundle = out_dir.resolve()
    if bundle.exists():
        shutil.rmtree(bundle)
    (bundle / "bin").mkdir(parents=True)
    shutil.copyfile(ui_tool_exe, bundle / "bin" / "auto-ui-tool")
    shutil.copyfile(auto_exe, bundle / "bin" / "auto")
    shutil.copyfile(ui_root / "scripts" / "aunix_wayland_suite.py", bundle / "aunix_wayland_suite.py")
    if (ui_root / "tests" / "product").exists():
        copy_filtered(ui_root / "tests" / "product", bundle / "tests" / "product")
    for rel in fixture_dirs:
        if (ui_root / rel).exists():
            copy_filtered(ui_root / rel, bundle / rel)

    rustc_ver = subprocess.check_output(["rustc", "--version"], text=True).strip()
    zig_ver = subprocess.check_output([str(zig), "version"], text=True).strip()

    ui980_meta = None
    if checked_av:
        t_980 = time.monotonic()
        host_env = _clean_host_env()
        prep_exe = _build_host_prepare_ui980(ui_root, host_target, host_env)
        ui980_root = bundle / "ui980"
        prep_run = subprocess.run(
            [
                str(prep_exe),
                "--target",
                TARGET,
                "--out-root",
                str(ui980_root),
                "--rustc-identity",
                rustc_ver,
                "--linker",
                env_meta["linker"],
                "--strip-debuginfo",
            ],
            cwd=str(ui_root),
            env=host_env,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        if prep_run.returncode != 0:
            raise RuntimeError(f"prepare_ui980_target failed:\n{prep_run.stderr}\n{prep_run.stdout}")
        ui980_meta = verify_ui980_bundle(ui980_root, rustc_ver, cross_mod=env_meta["cross_mod"])
        stage_times["build_ui980_s"] = round(time.monotonic() - t_980, 3)

    files = {}
    for p in sorted(bundle.rglob("*")):
        if p.is_file():
            files[p.relative_to(bundle).as_posix()] = {
                "sha256": sha256_file(p),
                "size": p.stat().st_size,
            }

    manifest = {
        "plan": plan_label,
        "checked_av": bool(checked_av),
        "target": TARGET,
        "zig_target": ZIG_TARGET,
        "cross_mode": env_meta["mode"],
        "toolchain_fingerprint": env_meta["toolchain_fingerprint"],
        "sdk_manifest_sha256": env_meta["sdk_manifest_sha256"],
        "auto_ui_tools_features": tools_features,
        "auto_man_features": "--no-default-features --features core",
        "rustc": rustc_ver,
        "zig": zig_ver,
        "auto_ui_rev": git_rev(ui_root),
        "auto_man_rev": man_rev,
        "auto_ui_cargo_lock_sha256": sha256_file(ui_root / "Cargo.lock"),
        "auto_man_cargo_lock_sha256": sha256_file(man_dir / "Cargo.lock"),
        "sysroot_openssl": sysroot_meta,
        "elf_checks": {
            "auto_ui_tool": ui_tool_elf,
            "auto": auto_elf,
        },
        "prepared_ui980": ui980_meta,
        "link_time_deps": [
            {
                "crate": "openssl-sys",
                "ladder_step": "2 (Aunix sysroot)",
                "detail": "OPENSSL_INCLUDE_DIR + OPENSSL_LIB_DIR + OPENSSL_NO_VENDOR=1 from verified Aunix OpenSSL SDK",
            },
            {
                "crate": "libsqlite3-sys / zstd-sys / lzma-sys / bzip2-sys / ring",
                "ladder_step": "1 (vendored/C-source via zig cc)",
                "detail": "Compiled from C sources via zig cc -target x86_64-linux-gnu.2.42 -fPIC",
            },
        ],
        "stage_seconds": stage_times,
        "build_seconds": round(time.monotonic() - t0, 2),
        "files": files,
    }
    manifest_path = bundle / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False), encoding="utf-8")
    return {
        "bundle": str(bundle),
        "manifest_path": str(manifest_path),
        "manifest_sha256": sha256_file(manifest_path),
        "checked_av": bool(checked_av),
        "files_count": len(files),
        "toolchain_fingerprint": env_meta["toolchain_fingerprint"],
        "sdk_manifest_sha256": env_meta["sdk_manifest_sha256"],
        "auto_ui_rev": manifest["auto_ui_rev"],
        "auto_man_rev": manifest["auto_man_rev"],
        "stage_seconds": stage_times,
        "build_seconds": manifest["build_seconds"],
        "prepared_ui980": ui980_meta,
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True, type=Path, help="Output bundle directory")
    parser.add_argument("--zig", default=DEFAULT_ZIG, type=Path)
    parser.add_argument("--host", default=DEFAULT_HOST)
    parser.add_argument("--work", default=Path(r"D:\autostack\plan-artifacts\plan-153\cross-work"), type=Path)
    parser.add_argument("--sysroot", default=Path(r"D:\autostack\plan-artifacts\plan-153\sysroot-openssl"), type=Path)
    parser.add_argument("--toolchain", default=None, type=Path, help="X1 toolchain.json from aunix_cross.py")
    parser.add_argument("--sdk-sha256", default=None, help="Independent expected SHA-256 of verified offline sysroot-manifest.json")
    parser.add_argument("--offline-sdk", action="store_true", help="Force offline sysroot verification without SSH/legacy cache")
    parser.add_argument("--checked-av", action="store_true", help="Cross-build checked AV auto-ui-tool (ace-vue) and prebuilt Linux ui980 provider")
    parser.add_argument("--target-dir", default=None, type=Path, help="Target dir for auto-ui cross build")
    parser.add_argument("--man-target-dir", default=None, type=Path, help="Target dir for auto-man cross build")
    parser.add_argument("--host-target-dir", default=None, type=Path, help="Target dir for host prepare_ui980_target")
    parser.add_argument("--man-root", default=None, type=Path, help="Explicit sibling auto-man repo root")
    parser.add_argument("--expected-man-rev", default=None, help="Fail closed if auto-man HEAD differs")
    args = parser.parse_args()

    ui_root = Path(__file__).resolve().parents[1]
    summary = prepare_tools_bundle(
        ui_root=ui_root,
        out_dir=args.out.resolve(),
        work_dir=args.work.resolve(),
        zig=args.zig.resolve(),
        sysroot=args.sysroot.resolve(),
        host=args.host,
        toolchain=args.toolchain.resolve() if args.toolchain else None,
        sdk_sha256=args.sdk_sha256,
        offline_sdk=args.offline_sdk,
        checked_av=args.checked_av,
        target_dir=args.target_dir.resolve() if args.target_dir else None,
        man_target_dir=args.man_target_dir.resolve() if args.man_target_dir else None,
        host_target_dir=args.host_target_dir.resolve() if args.host_target_dir else None,
        man_root=args.man_root.resolve() if args.man_root else None,
        expected_man_rev=args.expected_man_rev,
    )
    print(json.dumps(summary, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
