#!/usr/bin/env python3
"""Cross-compile auto-ui-tool and auto (core) on Windows via Zig for Aunix NixOS."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import time

TARGET = "x86_64-unknown-linux-gnu"
ZIG_TARGET = "x86_64-linux-gnu.2.42"
DEFAULT_ZIG = Path(r"D:\soft\zig\zig.exe")
DEFAULT_HOST = "visus@192.168.29.131"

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


def _load_aunix_sdk():
    import importlib.util

    sdk_path = Path(__file__).resolve().parent / "aunix_sdk.py"
    existing = sys.modules.get("aunix_sdk")
    if existing is not None and getattr(existing, "__file__", None):
        if Path(existing.__file__).resolve() == sdk_path:
            return existing
    spec = importlib.util.spec_from_file_location("aunix_sdk", str(sdk_path))
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Failed to load aunix_sdk module from {sdk_path}")
    mod = importlib.util.module_from_spec(spec)
    sys.modules["aunix_sdk"] = mod
    spec.loader.exec_module(mod)
    return mod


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
    for line in proc.stdout.splitlines():
        if not line.startswith("{"):
            continue
        row = json.loads(line)
        if row.get("reason") == "compiler-artifact" and row.get("executable") and row["target"]["name"] == bin_name:
            exes.append(Path(row["executable"]))
    if len(exes) != 1:
        raise RuntimeError(f"Expected 1 executable for {bin_name}, got {exes}")
    return exes[0]


def copy_filtered(src: Path, dst: Path):
    shutil.copytree(src, dst, ignore=shutil.ignore_patterns(*IGNORE_NAMES), dirs_exist_ok=True)


def git_rev(repo: Path) -> str:
    return subprocess.check_output(["git", "-C", str(repo), "rev-parse", "HEAD"], text=True).strip()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True, type=Path, help="Output bundle directory")
    parser.add_argument("--zig", default=DEFAULT_ZIG, type=Path)
    parser.add_argument("--host", default=DEFAULT_HOST)
    parser.add_argument("--work", default=Path(r"D:\autostack\plan-artifacts\plan-153\cross-work"), type=Path)
    parser.add_argument("--sysroot", default=Path(r"D:\autostack\plan-artifacts\plan-153\sysroot-openssl"), type=Path)
    parser.add_argument("--sdk-sha256", default=None, help="Independent expected SHA-256 of verified offline sysroot-manifest.json")
    parser.add_argument("--offline-sdk", action="store_true", help="Force offline sysroot verification without SSH/legacy cache")
    parser.add_argument("--checked-av", action="store_true", help="Cross-build checked AV auto-ui-tool (ace-vue) and prebuilt Linux ui980 provider")
    args = parser.parse_args()

    ui_root = Path(__file__).resolve().parents[1]
    man_root = ui_root.parent / "auto-man"
    if not (man_root / "Cargo.toml").is_file():
        for anc in ui_root.parents[1:]:
            cand = anc / "auto-man"
            if (cand / "Cargo.toml").is_file():
                man_root = cand
                break
    if not (man_root / "Cargo.toml").is_file():
        raise RuntimeError(f"Missing sibling auto-man repo at {man_root}")

    t0 = time.monotonic()
    sysroot_meta = ensure_openssl_sysroot(
        args.sysroot,
        args.host,
        sdk_sha256=args.sdk_sha256,
        offline=(True if args.offline_sdk else None),
    )
    env = cross_env(args.zig, args.work, args.sysroot)

    if args.checked_av:
        ui_tool_args = ["-p", "auto-ui-tools", "--bin", "auto-ui-tool"]
        tools_features = "default (ace-vue / ace-bridge enabled on Linux)"
        plan_label = "PLAN-250"
        fixture_dirs = CHECKED_AV_FIXTURE_DIRS
    else:
        ui_tool_args = ["-p", "auto-ui-tools", "--no-default-features", "--bin", "auto-ui-tool"]
        tools_features = "--no-default-features (ace-vue/ace-bridge omitted on Linux: ace_abi::rust_provider and auto_lang_ace_host are cfg(windows))"
        plan_label = "PLAN-153"
        fixture_dirs = FIXTURE_DIRS

    ui_tool_exe = cargo_build_bin(ui_root, ui_tool_args, "auto-ui-tool", env, ui_root / "target")
    auto_exe = cargo_build_bin(
        man_root, ["-p", "auto", "--no-default-features", "--features", "core"], "auto", env, man_root / "target", locked=False
    )
    check_elf_x86_64(ui_tool_exe)
    check_elf_x86_64(auto_exe)

    bundle = args.out.resolve()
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
    zig_ver = subprocess.check_output([str(args.zig), "version"], text=True).strip()

    ui980_meta = None
    if args.checked_av:
        host_env = dict(os.environ)
        for k in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"):
            host_env.pop(k, None)
        prep_bin = subprocess.run(
            [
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
                str(ui_root / "target"),
            ],
            cwd=str(ui_root),
            env=host_env,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        if prep_bin.returncode != 0:
            raise RuntimeError(f"Failed to build host prepare_ui980_target:\n{prep_bin.stderr}\n{prep_bin.stdout[-2000:]}")
        prep_exe = ui_root / "target" / "release" / "examples" / ("prepare_ui980_target.exe" if os.name == "nt" else "prepare_ui980_target")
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
                str(args.work.resolve() / "zig-ld.cmd"),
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
        ui980_meta = json.loads(prep_run.stdout)
        check_elf_x86_64(Path(ui980_meta["cdylib"]))

    files = {}
    for p in sorted(bundle.rglob("*")):
        if p.is_file():
            files[p.relative_to(bundle).as_posix()] = {
                "sha256": sha256_file(p),
                "size": p.stat().st_size,
            }

    manifest = {
        "plan": plan_label,
        "checked_av": bool(args.checked_av),
        "target": TARGET,
        "zig_target": ZIG_TARGET,
        "auto_ui_tools_features": tools_features,
        "auto_man_features": "--no-default-features --features core",
        "rustc": rustc_ver,
        "zig": zig_ver,
        "auto_ui_rev": git_rev(ui_root),
        "auto_man_rev": git_rev(man_root),
        "auto_ui_cargo_lock_sha256": sha256_file(ui_root / "Cargo.lock"),
        "auto_man_cargo_lock_sha256": sha256_file(man_root / "Cargo.lock"),
        "sysroot_openssl": sysroot_meta,
        "prepared_ui980": ui980_meta,
        "link_time_deps": [
            {
                "crate": "openssl-sys",
                "ladder_step": "2 (Aunix sysroot)",
                "detail": "OPENSSL_INCLUDE_DIR + OPENSSL_LIB_DIR + OPENSSL_NO_VENDOR=1 from Aunix nix-ld openssl 3.6.5",
            },
            {
                "crate": "libsqlite3-sys / zstd-sys / lzma-sys / bzip2-sys / ring",
                "ladder_step": "1 (vendored/C-source via zig cc)",
                "detail": "Compiled from C sources via zig cc -target x86_64-linux-gnu.2.42 -fPIC",
            },
        ],
        "build_seconds": round(time.monotonic() - t0, 2),
        "files": files,
    }
    manifest_path = bundle / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False), encoding="utf-8")
    print(
        json.dumps(
            {
                "bundle": str(bundle),
                "manifest_sha256": sha256_file(manifest_path),
                "files_count": len(files),
                "build_seconds": manifest["build_seconds"],
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
