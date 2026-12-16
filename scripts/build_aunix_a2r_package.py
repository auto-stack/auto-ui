#!/usr/bin/env python3
"""Cross-compile checked ACE A2R Linux app packages on Windows via Zig for Aunix NixOS."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

TARGET = "x86_64-unknown-linux-gnu"
ZIG_TARGET = "x86_64-linux-gnu.2.42"
DEFAULT_ZIG = Path(r"D:\soft\zig\zig.exe")
DEFAULT_SYSROOT = Path(r"D:\autostack\plan-artifacts\plan-153\sysroot-openssl")


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def cross_env(zig: Path, work: Path, sysroot: Path) -> dict:
    inc_dir = sysroot / "include" / "openssl"
    lib_dir = sysroot / "lib"
    if not (inc_dir / "ssl.h").is_file() or not (lib_dir / "libssl.so").is_file():
        raise FileNotFoundError(
            f"Missing cached OpenSSL sysroot at {sysroot}; run prepare_autoui_linux.py or pass --sysroot"
        )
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


def run_host_tool(ws_root: Path, sub_args: list[str]) -> str:
    prebuilt = ws_root / "target" / "debug" / ("emit-aunix-a2r-app.exe" if os.name == "nt" else "emit-aunix-a2r-app")
    if prebuilt.is_file():
        cmd = [str(prebuilt), *sub_args]
    else:
        cmd = [
            "cargo",
            "run",
            "--quiet",
            "--locked",
            "--manifest-path",
            str(ws_root / "Cargo.toml"),
            "-p",
            "auto-ui-tools",
            "--bin",
            "emit-aunix-a2r-app",
            "--",
            *sub_args,
        ]
    proc = subprocess.run(cmd, cwd=str(ws_root), capture_output=True, text=True, encoding="utf-8", errors="replace")
    if proc.returncode != 0:
        raise RuntimeError(f"Command failed ({proc.returncode}): {' '.join(cmd)}\n{proc.stdout}\n{proc.stderr}")
    return proc.stdout.strip()


def cargo_build_linux_bin(crate_dir: Path, target_dir: Path, bin_name: str, env: dict) -> Path:
    cmd = [
        "cargo",
        "build",
        "--offline",
        "--release",
        "--target",
        TARGET,
        "--target-dir",
        str(target_dir),
        "--bin",
        bin_name,
        "--message-format=json",
    ]
    proc = subprocess.run(cmd, cwd=str(crate_dir), env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if proc.returncode != 0:
        rendered = []
        for line in proc.stdout.splitlines():
            if line.startswith("{"):
                try:
                    msg = json.loads(line)
                    if msg.get("reason") == "compiler-message":
                        rendered.append(msg["message"]["rendered"])
                except Exception:
                    pass
        raise RuntimeError(f"Linux cross-compile failed:\n{''.join(rendered[-25:])}\n{proc.stderr}")
    for line in proc.stdout.splitlines():
        if line.startswith("{"):
            msg = json.loads(line)
            if (
                msg.get("reason") == "compiler-artifact"
                and msg.get("target", {}).get("name") == bin_name
                and "bin" in msg.get("target", {}).get("kind", [])
            ):
                for fname in msg.get("filenames", []):
                    p = Path(fname)
                    if p.suffix == "":
                        return p
    raise RuntimeError(f"Cargo produced no binary artifact for {bin_name}")


def emit_v04_mutations(valid_pkg: Path, valid_release: Path, mut_root: Path):
    if mut_root.exists():
        shutil.rmtree(mut_root)
    mut_root.mkdir(parents=True, exist_ok=True)
    orig_manifest = json.loads((valid_pkg / "package-manifest.json").read_text(encoding="utf-8"))
    app_id = orig_manifest["app_id"]
    bin_name = f"autonix-{app_id}"

    def make_case(name: str, mutate_fn):
        dst = mut_root / name
        shutil.copytree(valid_pkg, dst)
        m_path = dst / "package-manifest.json"
        m = json.loads(m_path.read_text(encoding="utf-8"))
        mutate_fn(dst, m, m_path)

    make_case(
        "bad-source-sha256",
        lambda d, m, mp: mp.write_text(json.dumps({**m, "source_sha256": "0" * 64}, indent=2), encoding="utf-8"),
    )
    make_case(
        "bad-elf-sha256",
        lambda d, m, mp: mp.write_text(json.dumps({**m, "elf_sha256": "f" * 64}, indent=2), encoding="utf-8"),
    )
    make_case(
        "wrong-arch",
        lambda d, m, mp: mp.write_text(json.dumps({**m, "arch": "aarch64"}, indent=2), encoding="utf-8"),
    )
    make_case(
        "wrong-abi",
        lambda d, m, mp: mp.write_text(json.dumps({**m, "abi": "x86_64-unknown-linux-musl"}, indent=2), encoding="utf-8"),
    )
    make_case(
        "traversal-entry",
        lambda d, m, mp: mp.write_text(json.dumps({**m, "entry": "../escape/bin"}, indent=2), encoding="utf-8"),
    )
    make_case(
        "unknown-schema",
        lambda d, m, mp: mp.write_text(json.dumps({**m, "schema": "auto.app/99"}, indent=2), encoding="utf-8"),
    )
    make_case(
        "duplicate-service",
        lambda d, m, mp: mp.write_text(json.dumps({**m, "services": ["svc-a", "svc-a"]}, indent=2), encoding="utf-8"),
    )
    make_case(
        "missing-binary",
        lambda d, m, mp: (d / "bin" / bin_name).unlink(),
    )
    make_case(
        "corrupt-elf-bytes",
        lambda d, m, mp: (d / "bin" / bin_name).write_bytes(b"NOT_AN_ELF"),
    )
    make_case(
        "cross-app-swap",
        lambda d, m, mp: mp.write_text(
            json.dumps({**m, "app_id": "other-app", "entry": "bin/autonix-other-app"}, indent=2),
            encoding="utf-8",
        ),
    )
    shutil.copy2(valid_release, mut_root / f"{app_id}.release.json")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--project", required=True, type=Path)
    parser.add_argument("--app-id", required=True)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--work", required=True, type=Path)
    parser.add_argument("--sysroot", type=Path, default=DEFAULT_SYSROOT)
    parser.add_argument("--zig", type=Path, default=DEFAULT_ZIG)
    parser.add_argument("--service", action="append", default=[])
    parser.add_argument("--inject-fail", choices=["link", "verify", "promote"], default=None)
    parser.add_argument("--emit-mutations", type=Path, default=None)
    args = parser.parse_args()

    ws_root = Path(__file__).resolve().parents[1]
    project = args.project if args.project.is_absolute() else (ws_root / args.project).resolve()
    out_dir = args.out.resolve()
    work_dir = args.work.resolve()
    crate_dir = work_dir / f"crate-{args.app_id}"
    staging_dir = work_dir / f"staging-{args.app_id}-{os.getpid()}"
    target_dir = work_dir / "target"
    release_out = out_dir.parent / f"{args.app_id}.release.json"

    if crate_dir.exists():
        shutil.rmtree(crate_dir)

    emit_args = [
        "emit",
        "--project",
        str(project),
        "--app-id",
        args.app_id,
        "--out-crate",
        str(crate_dir),
        "--workspace",
        str(ws_root),
    ]
    for svc in args.service:
        emit_args.extend(["--service", svc])
    emit_out = run_host_tool(ws_root, emit_args)
    print(f"[emit] {emit_out}")

    if args.inject_fail == "link":
        main_rs = crate_dir / "src" / "main.rs"
        main_rs.write_text(main_rs.read_text(encoding="utf-8") + "\ncompile_error!(\"injected link failure\");\n", encoding="utf-8")

    env = cross_env(args.zig, work_dir / "zig-tools", args.sysroot)
    bin_name = f"autonix-{args.app_id}"
    elf_path = cargo_build_linux_bin(crate_dir, target_dir, bin_name, env)
    print(f"[build] elf={elf_path} size={elf_path.stat().st_size} sha256={sha256_file(elf_path)}")

    fin_args = [
        "finalize",
        "--staging",
        str(staging_dir),
        "--app-id",
        args.app_id,
        "--elf",
        str(elf_path),
        "--build-record",
        str(crate_dir / "build-record.json"),
        "--release-out",
        str(release_out),
        "--target-dir",
        str(out_dir),
    ]
    if args.inject_fail in ("verify", "promote"):
        fin_args.extend(["--inject-fail", args.inject_fail])
    fin_out = run_host_tool(ws_root, fin_args)
    print(f"[finalize] {fin_out}")

    if args.emit_mutations:
        emit_v04_mutations(out_dir, release_out, args.emit_mutations.resolve())
        print(f"[mutations] written to {args.emit_mutations.resolve()}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
