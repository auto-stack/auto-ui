#!/usr/bin/env python3
"""Aunix COSMIC Wayland admission and verification suite for PLAN-153."""

import argparse
import glob
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import socket
import stat
import struct
import subprocess
import sys
import time
import urllib.request

EXPECTED_RUNTIME_LIBS = (
    "libwayland-client.so.0",
    "libwayland-egl.so.1",
    "libwayland-cursor.so.0",
    "libxkbcommon.so.0",
    "libEGL.so.1",
    "libGL.so.1",
    "libvulkan.so.1",
    "libfontconfig.so.1",
    "libfreetype.so.6",
    "libdbus-1.so.3",
)

FORBIDDEN_X11_RE = re.compile(r"(libX11|XOpenDisplay|libxcb|xkbcommon-x11)", re.I)


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def find_nix_tool(name: str, pattern: str) -> str:
    found = shutil.which(name)
    if found:
        return found
    matches = sorted(glob.glob(pattern))
    if not matches:
        raise RuntimeError(f"Missing required tool on Aunix: {name} ({pattern})")
    return matches[0]


def is_elf64_x86_64(path: Path) -> bool:
    try:
        b = path.read_bytes()[:20]
        return len(b) >= 20 and b[:4] == b"\x7fELF" and b[4] == 2 and struct.unpack_from("<H", b, 18)[0] == 0x3E
    except OSError:
        return False


def discover_runtime_libs() -> tuple[dict[str, str], list[str]]:
    resolved = {}
    dirs = []
    search_bases = ["/run/opengl-driver/lib", "/run/current-system/sw/lib"]
    for lib in EXPECTED_RUNTIME_LIBS:
        hit = None
        for base in search_bases:
            cand = Path(base) / lib
            if cand.exists() and is_elf64_x86_64(cand.resolve()):
                hit = str(cand.resolve())
                break
        if not hit:
            matches = [m for m in sorted(glob.glob(f"/nix/store/*/lib/{lib}")) if is_elf64_x86_64(Path(m))]
            if matches:
                hit = matches[0]
        if not hit:
            raise RuntimeError(f"Missing required runtime library on Aunix: {lib}")
        resolved[lib] = hit
        parent = str(Path(hit).parent)
        if parent not in dirs:
            dirs.append(parent)
    if Path("/run/opengl-driver/lib").is_dir():
        dirs.append("/run/opengl-driver/lib")
    nix_ld_path = os.environ.get("NIX_LD_LIBRARY_PATH", "/run/current-system/sw/share/nix-ld/lib")
    for p in nix_ld_path.split(":"):
        if p and Path(p).is_dir() and p not in dirs:
            dirs.append(p)
    return resolved, dirs


def admit_bundle(bundle: Path, expected_manifest_sha: str) -> dict:
    manifest_path = bundle / "manifest.json"
    if not manifest_path.is_file():
        raise RuntimeError(f"Admission failed: missing manifest.json in {bundle}")
    actual_sha = sha256_file(manifest_path)
    if actual_sha != expected_manifest_sha:
        raise RuntimeError(
            f"Admission failed: manifest SHA-256 mismatch (expected {expected_manifest_sha}, got {actual_sha})"
        )
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    for rel, meta in manifest["files"].items():
        fpath = bundle / rel
        if not fpath.is_file():
            raise RuntimeError(f"Admission failed: missing bundled file {rel}")
        fsha = sha256_file(fpath)
        if fsha != meta["sha256"]:
            raise RuntimeError(f"Admission failed: SHA-256 mismatch for {rel} ({fsha} != {meta['sha256']})")
    for bin_rel in ("bin/auto-ui-tool", "bin/auto"):
        bpath = bundle / bin_rel
        bpath.chmod(bpath.stat().st_mode | 0o755)
    return manifest


def run_elf_checks(bundle: Path, lib_dirs: list[str]) -> dict:
    file_bin = find_nix_tool("file", "/nix/store/*-file-*/bin/file")
    readelf_bin = find_nix_tool("readelf", "/nix/store/*-binutils-*/bin/readelf")
    nm_bin = find_nix_tool("nm", "/nix/store/*-binutils-*/bin/nm")
    ldd_bin = find_nix_tool("ldd", "/run/current-system/sw/bin/ldd")
    strings_bin = find_nix_tool("strings", "/nix/store/*-binutils-*/bin/strings")

    env = dict(os.environ, LD_LIBRARY_PATH=":".join(lib_dirs), LC_ALL="C")
    results = {}
    for bin_rel in ("bin/auto-ui-tool", "bin/auto"):
        bpath_obj = bundle / bin_rel
        if not is_elf64_x86_64(bpath_obj):
            raise RuntimeError(f"Wrong ELF architecture for {bin_rel}: not ELF64 x86-64")
        bpath = str(bpath_obj)
        f_out = subprocess.check_output([file_bin, bpath], env=env, text=True).strip()
        h_out = subprocess.check_output([readelf_bin, "-h", bpath], env=env, text=True)
        d_out = subprocess.check_output([readelf_bin, "-d", bpath], env=env, text=True)
        ldd_out = subprocess.check_output([ldd_bin, bpath], env=env, text=True)
        nm_out = subprocess.check_output([nm_bin, "-D", bpath], env=env, text=True)
        str_out = subprocess.check_output([strings_bin, bpath], env=env, text=True)

        if "x86-64" not in f_out and "x86-64" not in h_out:
            raise RuntimeError(f"Wrong ELF architecture for {bin_rel}: {f_out}")
        if "not found" in ldd_out:
            raise RuntimeError(f"Unresolved dynamic library in ldd for {bin_rel}:\n{ldd_out}")

        needed = re.findall(r"\(NEEDED\)\s+Shared library:\s+\[([^\]]+)\]", d_out)
        bad_needed = [n for n in needed if FORBIDDEN_X11_RE.search(n)]
        bad_nm = [l for l in nm_out.splitlines() if FORBIDDEN_X11_RE.search(l)]
        if bad_needed or bad_nm:
            raise RuntimeError(
                f"Forbidden X11 reference in {bin_rel}: needed={bad_needed}, nm={bad_nm[:5]}"
            )
        results[bin_rel] = {
            "file": f_out,
            "needed": needed,
            "ldd_lines": [l.strip() for l in ldd_out.splitlines() if l.strip()],
            "x11_needed": 0,
            "x11_nm_symbols": 0,
        }
    return results


def wayland_env(lib_dirs: list[str]) -> dict:
    env = dict(os.environ)
    env.pop("DISPLAY", None)
    env.pop("WINIT_UNIX_BACKEND", None)
    runtime_dir = env.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"
    wayland_display = env.get("WAYLAND_DISPLAY") or "wayland-1"
    sock = Path(runtime_dir) / wayland_display
    if not sock.exists() or not stat.S_ISSOCK(sock.stat().st_mode):
        raise RuntimeError(f"Wayland socket missing or not a socket: {sock}")
    env["XDG_RUNTIME_DIR"] = runtime_dir
    env["WAYLAND_DISPLAY"] = wayland_display
    env["LD_LIBRARY_PATH"] = ":".join(lib_dirs)
    return env


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def run_smoke(bundle: Path, out: Path, lib_dirs: list[str]) -> dict:
    env = wayland_env(lib_dirs)
    versions = {}
    for bin_rel in ("bin/auto-ui-tool", "bin/auto"):
        p = subprocess.run([str(bundle / bin_rel), "--version"], env=env, capture_output=True, text=True, check=True)
        if p.stderr:
            raise RuntimeError(f"Non-empty stderr for {bin_rel} --version: {p.stderr}")
        versions[bin_rel] = p.stdout.strip()

    # Launch minimal AutoUI app (chart-widgets-demo) over pure Wayland
    port = free_port()
    app_dir = bundle / "examples" / "chart-widgets-demo"
    log_path = out / "smoke-wayland.log"
    run_env = dict(
        env,
        AUTO_UI_ENGINE="ace",
        AUTO_UI_TOOL_BIN=str(bundle / "bin" / "auto-ui-tool"),
        AUTOUI_MCP_PORT=str(port),
        AUTO_VM_STORAGE_FILE=str(out / "smoke-vm-storage.json"),
    )
    t0 = time.monotonic()
    with log_path.open("wb") as logf:
        proc = subprocess.Popen(
            [str(bundle / "bin" / "auto-ui-tool"), "run-vm", "."],
            cwd=str(app_dir),
            env=run_env,
            stdout=logf,
            stderr=subprocess.STDOUT,
        )
        try:
            deadline = time.monotonic() + 10.0
            snapshot_text = ""
            while time.monotonic() < deadline:
                if proc.poll() is not None:
                    raise RuntimeError(f"App exited early ({proc.returncode}): {log_path.read_text(errors='replace')}")
                try:
                    req = urllib.request.Request(
                        f"http://127.0.0.1:{port}/mcp",
                        data=json.dumps(
                            {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "autoui_snapshot", "arguments": {"include_styles": False}}}
                        ).encode(),
                        headers={"Content-Type": "application/json"},
                    )
                    with urllib.request.urlopen(req, timeout=2) as resp:
                        res = json.load(resp)
                    txt = "\n".join(c.get("text", "") for c in res.get("result", {}).get("content", []))
                    if "ChartWidgets Showcase" in txt:
                        snapshot_text = txt
                        break
                except Exception:
                    pass
                time.sleep(0.1)
            if not snapshot_text:
                raise RuntimeError(f"Timed out waiting for Wayland snapshot; log:\n{log_path.read_text(errors='replace')}")

            # Capture real screenshot
            s_req = urllib.request.Request(
                f"http://127.0.0.1:{port}/mcp",
                data=json.dumps(
                    {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "autoui_screenshot", "arguments": {}}}
                ).encode(),
                headers={"Content-Type": "application/json"},
            )
            with urllib.request.urlopen(s_req, timeout=5) as resp:
                s_res = json.load(resp)
            s_txt = "\n".join(c.get("text", "") for c in s_res.get("result", {}).get("content", []))
            m = re.search(r"Screenshot saved to: (.+)", s_txt)
            if not m:
                raise RuntimeError(f"Screenshot failed: {s_txt}")
            shot_src = Path(m.group(1).strip())
            shot_dst = out / "smoke-wayland.png"
            shutil.copyfile(shot_src, shot_dst)
            raw_png = shot_dst.read_bytes()
            if len(raw_png) < 5000 or not raw_png.startswith(b"\x89PNG\r\n\x1a\n"):
                raise RuntimeError(f"Invalid or tiny screenshot: {len(raw_png)} bytes")
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=2)

    # Confirm port freed
    with socket.socket() as probe:
        probe.settimeout(0.5)
        if probe.connect_ex(("127.0.0.1", port)) == 0:
            raise RuntimeError(f"MCP port {port} lingered after smoke exit")

    return {
        "versions": versions,
        "wayland_display": env["WAYLAND_DISPLAY"],
        "xdg_runtime_dir": env["XDG_RUNTIME_DIR"],
        "screenshot_bytes": shot_dst.stat().st_size,
        "screenshot_sha256": sha256_file(shot_dst),
        "elapsed_seconds": round(time.monotonic() - t0, 3),
    }


def check_tampered_manifest_rejected(bundle: Path) -> dict:
    """Verify admit_bundle rejects a mismatched manifest digest; false-accept raises AssertionError."""
    try:
        admit_bundle(bundle, "0" * 64)
    except RuntimeError as e:
        return {"rejected": True, "detail": str(e)}
    else:
        raise AssertionError("Negative control failed: tampered manifest SHA-256 was accepted")


def verify_wrong_arch_bundle_copy(bundle: Path, arm64_bin: Path, work_dir: Path, lib_dirs: list[str]) -> dict:
    """Replace bin/auto-ui-tool with an ARM64 ELF64 in a self-consistent copy; confirm static arch rejection."""
    copy_dir = work_dir / "wrong-arch-bundle"
    if copy_dir.exists():
        shutil.rmtree(copy_dir)
    shutil.copytree(bundle, copy_dir)
    dst_bin = copy_dir / "bin" / "auto-ui-tool"
    shutil.copyfile(arm64_bin, dst_bin)
    dst_bin.chmod(0o755)
    manifest_path = copy_dir / "manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    manifest["files"]["bin/auto-ui-tool"]["sha256"] = sha256_file(dst_bin)
    manifest["files"]["bin/auto-ui-tool"]["size"] = dst_bin.stat().st_size
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    new_sha = sha256_file(manifest_path)

    # Must pass admit_bundle cleanly so architecture gate is genuinely reached.
    admit_bundle(copy_dir, new_sha)
    try:
        run_elf_checks(copy_dir, lib_dirs)
    except RuntimeError as e:
        if "Wrong ELF architecture" not in str(e):
            raise
        return {"rejected": True, "detail": str(e)}
    else:
        raise AssertionError("Negative control failed: ARM64 ELF64 bundle copy was accepted by run_elf_checks")


def validate_missing_wayland_result(returncode: int, stdout: str, stderr: str) -> dict:
    """Validate that a missing-Wayland run failed for display unavailability, not vm-retired."""
    combined = f"{stdout}\n{stderr}".strip()
    if returncode == 0:
        raise RuntimeError("Negative control failed: app exited 0 with no Wayland session")
    if "ace.ui/vm-retired" in combined:
        raise RuntimeError(
            f"Negative control false-pass: app exited {returncode} due to ace.ui/vm-retired before Wayland init: {combined[:800]}"
        )
    low = combined.lower()
    if not any(tok in low for tok in ("wayland", "display", "eventlooperror", "graphics")):
        raise RuntimeError(
            f"Negative control failed: app exited {returncode} without a Wayland/display error: {combined[:800]}"
        )
    return {
        "exit_code": returncode,
        "rejected": True,
        "detail": combined[:800],
    }


def run_negatives(bundle: Path, out: Path, lib_dirs: list[str]) -> dict:
    results = {}
    # 1. Missing Wayland session (both WAYLAND_DISPLAY and DISPLAY unset)
    env_no_wl = dict(
        os.environ,
        AUTO_UI_ENGINE="ace",
        AUTO_UI_TOOL_BIN=str(bundle / "bin" / "auto-ui-tool"),
        LD_LIBRARY_PATH=":".join(lib_dirs),
    )
    env_no_wl.pop("WAYLAND_DISPLAY", None)
    env_no_wl.pop("DISPLAY", None)
    env_no_wl["XDG_RUNTIME_DIR"] = "/nonexistent-runtime-dir"
    p1 = subprocess.run(
        [str(bundle / "bin" / "auto-ui-tool"), "run-vm", "."],
        cwd=str(bundle / "examples" / "chart-widgets-demo"),
        env=env_no_wl,
        capture_output=True,
        text=True,
        timeout=15,
    )
    results["missing_wayland_session"] = validate_missing_wayland_result(p1.returncode, p1.stdout, p1.stderr)

    # 2. Tampered manifest SHA-256 (distinct try/except/else so false-accept fails with AssertionError)
    results["tampered_manifest"] = check_tampered_manifest_rejected(bundle)

    # 3. Wrong-arch ELF probe
    bad_elf = out / "wrong-arch-probe.bin"
    bad_elf.write_bytes(b"\x7fELF\x01\x01\x01" + b"\x00" * 57)  # 32-bit ELF
    file_bin = find_nix_tool("file", "/nix/store/*-file-*/bin/file")
    fout = subprocess.check_output([file_bin, str(bad_elf)], env=dict(os.environ, LC_ALL="C"), text=True).strip()
    if "x86-64" in fout:
        raise RuntimeError("Negative control failed: 32-bit ELF detected as x86-64")
    results["wrong_arch_elf"] = {"rejected": True, "file_output": fout}
    return results


def run_product(bundle: Path, out: Path, lib_dirs: list[str]) -> dict:
    env = wayland_env(lib_dirs)
    env["AUTOUI_DIRECT_VM_TOOL"] = "1"
    env["AUTO_UI_TOOL_BIN"] = str(bundle / "bin" / "auto-ui-tool")
    py = sys.executable
    ui_tool = str(bundle / "bin" / "auto-ui-tool")
    chart_cases = (
        "four-charts",
        "signed-baseline-oracle",
        "migrated-024-charts",
        "narrow-visual",
        "scatter-selection",
        "scatter-reopen-negative",
        "histogram-selection",
        "histogram-reopen-negative",
        "sparkline-selection",
        "sparkline-reopen-negative",
        "combo-selection",
        "combo-reopen-negative",
        "heatmap-selection",
        "heatmap-reopen-negative",
        "heatmap-receipts",
        "map-chart-selection",
        "map-chart-reopen-negative",
        "map-chart-narrow",
        "exit",
        "autocharts-consumer",
    )
    chart_results = {}
    chart_script = str(bundle / "tests" / "product" / "verify_chart_widgets.py")
    for case in chart_cases:
        case_out = out / "product-chart-widgets" / case
        subprocess.run(
            [py, "-B", chart_script, "--auto-bin", ui_tool, "--ui-tool-bin", ui_tool,
             "--out-dir", str(case_out), "--backend", "native", "--case", case, "--prepare"],
            cwd=str(bundle), env=env, check=True, capture_output=True, text=True, timeout=60,
        )
        t0 = time.monotonic()
        proc = subprocess.run(
            [py, "-B", chart_script, "--auto-bin", ui_tool, "--ui-tool-bin", ui_tool,
             "--out-dir", str(case_out), "--backend", "native", "--case", case],
            cwd=str(bundle), env=env, capture_output=True, text=True, timeout=60,
        )
        wall = round(time.monotonic() - t0, 3)
        if proc.returncode != 0:
            raise RuntimeError(f"verify_chart_widgets {case} failed ({proc.returncode}):\n{proc.stdout}\n{proc.stderr}")
        res_json = json.loads(proc.stdout)
        if res_json.get("status") != "pass":
            raise RuntimeError(f"verify_chart_widgets {case} not pass: {res_json}")
        if wall > 10.0:
            raise RuntimeError(f"verify_chart_widgets {case} exceeded 10s budget: {wall}s")
        shots = [
            {"name": p.name, "bytes": p.stat().st_size, "sha256": sha256_file(p)}
            for p in sorted(case_out.glob("*.png"))
        ]
        for s in shots:
            if s["bytes"] < 1000:
                raise RuntimeError(f"Tiny screenshot in {case}: {s}")
        chart_results[case] = {"duration_s": res_json.get("duration_s", wall), "wall_s": wall, "screenshots": shots}

    fd_out = out / "product-file-dialog"
    fd_script = str(bundle / "tests" / "product" / "verify_file_dialog.py")
    t0 = time.monotonic()
    fd_proc = subprocess.run(
        [py, "-B", fd_script, "--auto-bin", ui_tool, "--ui-tool-bin", ui_tool, "--out-dir", str(fd_out), "--visual-only"],
        cwd=str(bundle), env=env, capture_output=True, text=True, timeout=60,
    )
    fd_wall = round(time.monotonic() - t0, 3)
    if fd_proc.returncode != 0:
        raise RuntimeError(f"verify_file_dialog failed ({fd_proc.returncode}):\n{fd_proc.stdout}\n{fd_proc.stderr}")
    fd_json = json.loads(fd_proc.stdout)
    if fd_json.get("outcome") != "pass":
        raise RuntimeError(f"verify_file_dialog outcome not pass: {fd_json}")
    fd_shots = [
        {"name": p.name, "bytes": p.stat().st_size, "sha256": sha256_file(p)}
        for p in sorted(fd_out.glob("*.png"))
    ]

    # Confirm zero lingering auto-ui-tool processes
    lingering = subprocess.run(["pgrep", "-u", str(os.getuid()), "-f", "auto-ui-tool"], capture_output=True, text=True)
    if lingering.returncode == 0 and lingering.stdout.strip():
        raise RuntimeError(f"Lingering auto-ui-tool processes after product suite: {lingering.stdout}")

    return {
        "chart_widgets": chart_results,
        "file_dialog": {"wall_s": fd_wall, "sessions": len(fd_json.get("sessions", [])), "screenshots": fd_shots},
        "lingering_processes": 0,
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--bundle", required=True, type=Path)
    parser.add_argument("--manifest-sha256", required=True)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--stage", choices=("admit", "elf", "smoke", "negative", "product", "all"), default="all")
    args = parser.parse_args()

    bundle = args.bundle.resolve()
    manifest = admit_bundle(bundle, args.manifest_sha256)
    runtime_libs, lib_dirs = discover_runtime_libs()

    if args.out.exists():
        raise RuntimeError(f"Refusing to reuse existing output dir: {args.out}")
    args.out.mkdir(parents=True)

    report = {
        "plan": "PLAN-153",
        "manifest_sha256": args.manifest_sha256,
        "auto_ui_rev": manifest["auto_ui_rev"],
        "auto_man_rev": manifest["auto_man_rev"],
        "runtime_libs": runtime_libs,
        "stages": {},
    }

    if args.stage in ("admit", "all"):
        report["stages"]["admit"] = {"ok": True, "files_verified": len(manifest["files"])}
    if args.stage in ("elf", "all"):
        report["stages"]["elf"] = run_elf_checks(bundle, lib_dirs)
    if args.stage in ("smoke", "all"):
        report["stages"]["smoke"] = run_smoke(bundle, args.out, lib_dirs)
    if args.stage in ("negative", "all"):
        report["stages"]["negative"] = run_negatives(bundle, args.out, lib_dirs)
    if args.stage in ("product", "all"):
        report["stages"]["product"] = run_product(bundle, args.out, lib_dirs)

    (args.out / "report.json").write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
    print(json.dumps(report, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
