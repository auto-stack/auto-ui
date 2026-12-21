#!/usr/bin/env python3
"""Cross-compile checked ACE A2R Linux app packages for Aunix NixOS.

Supports both:
- Legacy Windows workflow (`--zig`, `--sysroot` without `--toolchain`/`--sdk-sha256`).
- Spark X1+X2 workflow (`--toolchain`, `--sdk-sha256`, `--zig`, `--sysroot`).
"""

from __future__ import annotations

import argparse
import importlib.util
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys

TARGET = "x86_64-unknown-linux-gnu"
ZIG_TARGET = "x86_64-linux-gnu.2.42"
DEFAULT_ZIG = Path(r"D:\soft\zig\zig.exe")
DEFAULT_SYSROOT = Path(r"D:\autostack\plan-artifacts\plan-153\sysroot-openssl")
FORBIDDEN_X11_NEEDED = ("libX11", "libxcb", "xkbcommon-x11")


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def _load_module(name: str, path: Path):
    if not path.is_file():
        raise FileNotFoundError(f"Required helper module not found: {path}")
    spec = importlib.util.spec_from_file_location(name, str(path))
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Failed to load Python module spec from {path}")
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


def _find_sibling_aunix_cross(ws_root: Path) -> Path:
    candidates = []
    env_lang = os.environ.get("AUTO_LANG_ROOT")
    if env_lang:
        candidates.append(Path(env_lang) / "scripts" / "aunix_cross.py")
    candidates.append(ws_root.parent / "auto-lang" / "scripts" / "aunix_cross.py")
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


def validate_output_paths(out_dir: Path, work_dir: Path, ws_root: Path) -> None:
    """Reject root, workspace root, overlapping paths, and symlinks."""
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


def _verify_host_arm64_elf(path: Path) -> None:
    data = path.read_bytes()[:20]
    if len(data) < 20 or data[:4] != b"\x7fELF" or data[4] != 2 or data[5] != 1:
        raise RuntimeError(f"Host tool is not a little-endian ELF64 binary: {path}")
    e_machine = struct.unpack_from("<H", data, 18)[0]
    if e_machine != 0x00B7:
        raise RuntimeError(
            f"Host tool has unexpected ELF machine 0x{e_machine:04x} (expected EM_AARCH64=0x00b7): {path}"
        )


def _parse_max_glibc(ver_tuple_or_str) -> tuple[int, ...] | None:
    if not ver_tuple_or_str:
        return None
    nums = re.findall(r"\d+", str(ver_tuple_or_str))
    return tuple(int(n) for n in nums) if nums else None


def cross_env(zig: Path, work: Path, sysroot: Path) -> dict:
    """Legacy Windows cross-compilation environment (preserved for compatibility)."""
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


def resolve_cross_env(
    ws_root: Path,
    zig: Path,
    work_dir: Path,
    sysroot: Path,
    toolchain: Path | None,
    sdk_sha256: str | None,
    extra_link_lib: str | None = None,
) -> tuple[dict[str, str], dict]:
    """Resolve target cross-compilation env via X1+X2 (or legacy Windows path)."""
    use_x1x2 = bool(toolchain or sdk_sha256 or os.name != "nt")
    if use_x1x2:
        if not toolchain or not sdk_sha256:
            raise ValueError(
                "Both --toolchain and --sdk-sha256 are required on non-Windows hosts (or when either is given)"
            )
        cross_path = _find_sibling_aunix_cross(ws_root)
        sdk_path = ws_root / "scripts" / "aunix_sdk.py"
        cross_mod = _load_module("aunix_cross_pkg", cross_path)
        sdk_mod = _load_module("aunix_sdk_pkg", sdk_path)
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
        meta = {
            "mode": "x1x2",
            "toolchain_fingerprint": cross_bundle["fingerprint"],
            "sdk_manifest_sha256": sdk_bundle["manifest_sha256"],
            "cross_mod": cross_mod,
        }
    else:
        env = cross_env(zig, work_dir / "zig-tools", sysroot)
        meta = {
            "mode": "legacy-windows",
            "toolchain_fingerprint": None,
            "sdk_manifest_sha256": None,
            "cross_mod": None,
        }

    if extra_link_lib:
        rf_key = "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS"
        prev = env.get(rf_key, "").strip()
        env[rf_key] = f"{prev} -C link-arg=-l{extra_link_lib}".strip()
    return env, meta


def build_verified_host_tool(ws_root: Path, host_target_dir: Path) -> Path:
    """Build `emit-aunix-a2r-app` cleanly and resolve its exact Cargo JSON artifact."""
    host_target_dir.mkdir(parents=True, exist_ok=True)
    cmd = [
        "cargo",
        "build",
        "--locked",
        "--manifest-path",
        str(ws_root / "Cargo.toml"),
        "-p",
        "auto-ui-tools",
        "--bin",
        "emit-aunix-a2r-app",
        "--target-dir",
        str(host_target_dir),
        "--message-format=json",
    ]
    env = dict(os.environ)
    for k in ("CARGO_BUILD_TARGET", "RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS"):
        env.pop(k, None)
    proc = subprocess.run(cmd, cwd=str(ws_root), env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")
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
        raise RuntimeError(f"Host emit-aunix-a2r-app build failed:\n{''.join(rendered[-10:])}\n{proc.stderr[-3000:]}")
    exes = []
    target_root = host_target_dir.resolve()
    for line in proc.stdout.splitlines():
        if not line.startswith("{"):
            continue
        row = json.loads(line)
        if (
            row.get("reason") == "compiler-artifact"
            and row.get("executable")
            and row.get("target", {}).get("name") == "emit-aunix-a2r-app"
            and "bin" in row.get("target", {}).get("kind", [])
        ):
            p = Path(row["executable"]).resolve()
            if p.is_file() and _is_relative_to(p, target_root):
                exes.append(p)
    if len(exes) != 1:
        raise RuntimeError(f"Expected 1 emit-aunix-a2r-app artifact under {target_root}, got {exes}")
    exe = exes[0]
    if os.name == "posix" and os.uname().machine == "aarch64":
        _verify_host_arm64_elf(exe)
    return exe


def run_host_tool(ws_root: Path, sub_args: list[str], host_tool: Path | None = None) -> str:
    if host_tool is not None:
        cmd = [str(host_tool), *sub_args]
    else:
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


def _parse_cargo_lock_packages(lock_path: Path) -> dict[tuple[str, str], str]:
    """Return {(name, version): source} for every [[package]] entry in Cargo.lock."""
    if not lock_path.is_file():
        raise FileNotFoundError(f"Cargo.lock not found: {lock_path}")
    pkgs: dict[tuple[str, str], str] = {}
    name: str | None = None
    version: str | None = None
    source: str = ""

    def flush() -> None:
        nonlocal name, version, source
        if name is not None and version is not None:
            pkgs[(name, version)] = source
        name = None
        version = None
        source = ""

    for raw in lock_path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if line == "[[package]]":
            flush()
        elif line.startswith("name = "):
            name = line.split("=", 1)[1].strip().strip('"')
        elif line.startswith("version = "):
            version = line.split("=", 1)[1].strip().strip('"')
        elif line.startswith("source = "):
            source = line.split("=", 1)[1].strip().strip('"')
    flush()
    return pkgs


def _extract_local_path_dep_names(crate_toml: Path | None) -> set[str]:
    """Extract inline local `path = "..."` dependency names declared in emitted Cargo.toml."""
    if crate_toml is None or not crate_toml.is_file():
        return set()
    names: set[str] = set()
    in_deps = False
    for raw in crate_toml.read_text(encoding="utf-8", errors="replace").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("[") and line.endswith("]"):
            in_deps = line == "[dependencies]"
            continue
        if not in_deps or "=" not in line:
            continue
        key, val = line.split("=", 1)
        if "{" in val and re.search(r'\bpath\s*=\s*["\']', val):
            names.add(key.strip().strip('"').strip("'"))
    return names


def _audit_lockfile_diff(
    ws_lock: Path,
    gen_lock: Path,
    app_id: str,
    crate_toml: Path | None = None,
) -> dict:
    """Ensure offline relock only added `autonix-<app_id>` / `a2r_biz` / declared local path deps."""
    allowed_added = {f"autonix-{app_id}", "a2r_biz"}
    local_path_deps = _extract_local_path_dep_names(crate_toml)
    ws_pkgs = _parse_cargo_lock_packages(ws_lock)
    gen_pkgs = _parse_cargo_lock_packages(gen_lock)

    ws_by_name: dict[str, set[tuple[str, str]]] = {}
    for (n, v), s in ws_pkgs.items():
        ws_by_name.setdefault(n, set()).add((v, s))

    gen_by_name: dict[str, set[tuple[str, str]]] = {}
    for (n, v), s in gen_pkgs.items():
        gen_by_name.setdefault(n, set()).add((v, s))

    unexpected_added: list[str] = []
    changed_existing: list[str] = []
    added_packages: list[str] = []

    for n, gen_entries in sorted(gen_by_name.items()):
        if n not in ws_by_name:
            is_allowed_local = n in local_path_deps and all(src == "" for _, src in gen_entries)
            if n not in allowed_added and not is_allowed_local:
                unexpected_added.append(f"{n}:{sorted(gen_entries)}")
            else:
                added_packages.append(n)
        else:
            ws_entries = ws_by_name[n]
            extra = gen_entries - ws_entries
            if extra:
                changed_existing.append(
                    f"{n}: ws={sorted(ws_entries)} gen_extra={sorted(extra)}"
                )

    if unexpected_added or changed_existing:
        parts = []
        if unexpected_added:
            parts.append(f"unexpected added packages: {unexpected_added}")
        if changed_existing:
            parts.append(f"changed existing packages: {changed_existing}")
        raise RuntimeError(
            f"Lockfile audit failed for {gen_lock}: " + "; ".join(parts)
        )

    return {
        "workspace_lock_sha256": sha256_file(ws_lock),
        "final_lock_sha256": sha256_file(gen_lock),
        "added_packages": added_packages,
    }


def _relock_generated_crate_offline(crate_dir: Path, env: dict) -> None:
    """Refresh only the isolated generated crate's Cargo.lock offline."""
    meta = subprocess.run(
        [
            "cargo",
            "metadata",
            "--manifest-path",
            str(crate_dir / "Cargo.toml"),
            "--offline",
            "--format-version",
            "1",
        ],
        cwd=str(crate_dir),
        env=env,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if meta.returncode != 0:
        raise RuntimeError(f"Offline relock failed for {crate_dir}:\n{meta.stderr[-2500:]}")


def cargo_build_linux_bin(
    crate_dir: Path,
    target_dir: Path,
    bin_name: str,
    env: dict,
    cross_mod=None,
    ws_lock: Path | None = None,
    app_id: str | None = None,
) -> tuple[Path, dict, dict | None]:
    _relock_generated_crate_offline(crate_dir, env)
    lock_audit = None
    if ws_lock is not None and app_id is not None:
        lock_audit = _audit_lockfile_diff(
            ws_lock,
            crate_dir / "Cargo.lock",
            app_id,
            crate_toml=crate_dir / "Cargo.toml",
        )
    # Guard against stale top-level binary reuse when distinct generated crates
    # share the same package/bin name and --target-dir (deps/ cache stays intact).
    stale_bin = target_dir / TARGET / "release" / bin_name
    if stale_bin.is_file() or stale_bin.is_symlink():
        stale_bin.unlink()
    main_rs = crate_dir / "src" / "main.rs"
    if main_rs.is_file():
        main_rs.touch()
    cmd = [
        "cargo",
        "build",
        "--locked",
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
                    if msg.get("reason") == "compiler-message" and msg.get("message", {}).get("level") == "error":
                        rendered.append(msg["message"].get("rendered", ""))
                except Exception:
                    pass
        raise RuntimeError(f"Linux cross-compile failed:\n{''.join(rendered[-25:])}\n{proc.stderr}")

    exes = []
    target_arch_root = (target_dir / TARGET).resolve()
    for line in proc.stdout.splitlines():
        if not line.startswith("{"):
            continue
        msg = json.loads(line)
        if (
            msg.get("reason") == "compiler-artifact"
            and msg.get("executable")
            and msg.get("target", {}).get("name") == bin_name
            and "bin" in msg.get("target", {}).get("kind", [])
        ):
            p = Path(msg["executable"]).resolve()
            if p.is_file() and _is_relative_to(p, target_arch_root):
                exes.append(p)
    if len(exes) != 1:
        raise RuntimeError(f"Expected 1 Linux x86_64 artifact for {bin_name} under {target_arch_root}, got {exes}")
    elf_path = exes[0]

    elf_info: dict = {}
    if cross_mod is not None:
        elf_info = cross_mod.verify_x86_64_elf(elf_path)
        bad_needed = [
            n for n in elf_info.get("needed", []) if any(f.lower() in n.lower() for f in FORBIDDEN_X11_NEEDED)
        ]
        if bad_needed:
            raise RuntimeError(f"Forbidden X11 NEEDED in {elf_path}: {bad_needed}")
        max_glibc = _parse_max_glibc(elf_info.get("max_glibc_version"))
        if max_glibc is not None and max_glibc > (2, 42):
            raise RuntimeError(
                f"Binary {elf_path} requires glibc {elf_info.get('max_glibc_version')} (> 2.42)"
            )
    return elf_path, elf_info, lock_audit


def prepare_inc2_variant(src_project: Path, dst_project: Path, ws_root: Path) -> dict:
    """Copy a Counter project and mutate ONLY the active `.Inc -> { .count += 1 }` arm to `+= 2`."""
    if dst_project.exists():
        shutil.rmtree(dst_project)
    shutil.copytree(src_project, dst_project)

    pac_path = dst_project / "pac.at"
    if pac_path.is_file():
        themes_abs = (ws_root / "packages" / "themes").resolve().as_posix()
        pac_txt = pac_path.read_text(encoding="utf-8")
        pac_path.write_text(pac_txt.replace("../../../packages/themes", themes_abs), encoding="utf-8")

    app_at = dst_project / "src" / "front" / "app.at"
    lines = app_at.read_text(encoding="utf-8").splitlines(keepends=True)
    matches = []
    out_lines = []
    for idx, line in enumerate(lines):
        stripped = line.lstrip()
        if not stripped.startswith("//") and ".Inc -> { .count += 1 }" in line:
            matches.append(idx + 1)
            out_lines.append(line.replace(".Inc -> { .count += 1 }", ".Inc -> { .count += 2 }", 1))
        else:
            out_lines.append(line)
    if len(matches) != 1:
        raise ValueError(
            f"Expected exactly 1 active non-comment `.Inc -> {{ .count += 1 }}` in {app_at}, found lines {matches}"
        )
    app_at.write_text("".join(out_lines), encoding="utf-8")
    return {
        "project_dir": str(dst_project),
        "mutated_file": "src/front/app.at",
        "mutated_line": matches[0],
        "new_sha256": sha256_file(app_at),
    }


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


def build_a2r_package(
    *,
    ws_root: Path,
    project: Path,
    app_id: str,
    out_dir: Path,
    work_dir: Path,
    sysroot: Path,
    zig: Path,
    toolchain: Path | None = None,
    sdk_sha256: str | None = None,
    services: list[str] | None = None,
    emitter: str = "auto",
    inject_fail: str | None = None,
    extra_link_lib: str | None = None,
    emit_mutations: Path | None = None,
    target_dir: Path | None = None,
    host_tool: Path | None = None,
) -> dict:
    validate_output_paths(out_dir, work_dir, ws_root)
    crate_dir = work_dir / f"crate-{app_id}"
    staging_dir = work_dir / f"staging-{app_id}-{os.getpid()}"
    cargo_target = (target_dir or (work_dir / "target")).resolve()
    release_out = out_dir.parent / f"{app_id}.release.json"

    if host_tool is None:
        host_tool = build_verified_host_tool(ws_root, work_dir / "host-tool")
    host_tool_sha = sha256_file(host_tool)

    if crate_dir.exists():
        shutil.rmtree(crate_dir)

    emit_json_path = work_dir / f"emit-{app_id}.json"
    emit_args = [
        "emit",
        "--project",
        str(project),
        "--app-id",
        app_id,
        "--out-crate",
        str(crate_dir),
        "--workspace",
        str(ws_root),
        "--emitter",
        emitter,
        "--json-out",
        str(emit_json_path),
    ]
    for svc in services or []:
        emit_args.extend(["--service", svc])
    run_host_tool(ws_root, emit_args, host_tool=host_tool)
    emit_info = json.loads(emit_json_path.read_text(encoding="utf-8"))

    if inject_fail == "link":
        main_rs = crate_dir / "src" / "main.rs"
        main_rs.write_text(
            main_rs.read_text(encoding="utf-8") + '\ncompile_error!("injected link failure");\n',
            encoding="utf-8",
        )

    env, env_meta = resolve_cross_env(
        ws_root, zig, work_dir, sysroot, toolchain, sdk_sha256, extra_link_lib=extra_link_lib
    )
    bin_name = f"autonix-{app_id}"
    elf_path, elf_info, lock_audit = cargo_build_linux_bin(
        crate_dir,
        cargo_target,
        bin_name,
        env,
        cross_mod=env_meta["cross_mod"],
        ws_lock=ws_root / "Cargo.lock",
        app_id=app_id,
    )

    fin_args = [
        "finalize",
        "--staging",
        str(staging_dir),
        "--app-id",
        app_id,
        "--elf",
        str(elf_path),
        "--build-record",
        str(crate_dir / "build-record.json"),
        "--release-out",
        str(release_out),
        "--target-dir",
        str(out_dir),
    ]
    if inject_fail in ("verify", "promote", "release"):
        fin_args.extend(["--inject-fail", inject_fail])
    fin_out = run_host_tool(ws_root, fin_args, host_tool=host_tool)
    fin_info = json.loads(fin_out)

    if emit_mutations is not None:
        emit_v04_mutations(out_dir, release_out, emit_mutations.resolve())

    return {
        "app_id": app_id,
        "emitter": emit_info.get("emitter", emitter),
        "source_sha256": fin_info["source_sha256"],
        "a2r_lib_rs_sha256": emit_info.get("a2r_lib_rs_sha256"),
        "elf_sha256": fin_info["elf_sha256"],
        "manifest_sha256": fin_info["manifest_sha256"],
        "host_tool": str(host_tool),
        "host_tool_sha256": host_tool_sha,
        "elf_path": str(elf_path),
        "elf_info": elf_info,
        "toolchain_fingerprint": env_meta["toolchain_fingerprint"],
        "sdk_manifest_sha256": env_meta["sdk_manifest_sha256"],
        "lockfile_audit": lock_audit,
        "out_dir": str(out_dir),
        "release_out": str(release_out),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--project", required=True, type=Path)
    parser.add_argument("--app-id", required=True)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--work", required=True, type=Path)
    parser.add_argument("--sysroot", type=Path, default=DEFAULT_SYSROOT)
    parser.add_argument("--zig", type=Path, default=DEFAULT_ZIG)
    parser.add_argument("--toolchain", type=Path, default=None, help="X1 toolchain.json from aunix_cross.py")
    parser.add_argument("--sdk-sha256", default=None, help="Expected SHA-256 of X2 sysroot-manifest.json")
    parser.add_argument("--service", action="append", default=[])
    parser.add_argument("--emitter", choices=["auto", "checked-a2r", "rust-ui"], default="auto")
    parser.add_argument("--inject-fail", choices=["link", "verify", "promote", "release"], default=None)
    parser.add_argument("--extra-link-lib", default=None, help="Append -l<name> for real linker failure testing")
    parser.add_argument("--emit-mutations", type=Path, default=None)
    parser.add_argument("--target-dir", type=Path, default=None, help="Optional shared Cargo target dir inside work")
    args = parser.parse_args()

    ws_root = Path(__file__).resolve().parents[1]
    project = args.project if args.project.is_absolute() else (ws_root / args.project).resolve()
    result = build_a2r_package(
        ws_root=ws_root,
        project=project,
        app_id=args.app_id,
        out_dir=args.out.resolve(),
        work_dir=args.work.resolve(),
        sysroot=args.sysroot.resolve(),
        zig=args.zig.resolve(),
        toolchain=args.toolchain.resolve() if args.toolchain else None,
        sdk_sha256=args.sdk_sha256,
        services=args.service,
        emitter=args.emitter,
        inject_fail=args.inject_fail,
        extra_link_lib=args.extra_link_lib,
        emit_mutations=args.emit_mutations,
        target_dir=args.target_dir.resolve() if args.target_dir else None,
    )
    print(json.dumps(result, indent=2, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
