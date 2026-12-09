#!/usr/bin/env python3
"""PLAN-103 T-05 (AC-06 / W-PACK): AG023 Topdown-2D dual-backend (AC + A2R)
offline cold-bundle packager and producer-free B-side verifier.

Aligned with `age-examples` commit `a6232e5`
(`examples/m3/topdown-2d/tools/{run,verify,package}.py`):
  - Packages deterministic offline cold ZIP bundles for BOTH backends:
      * `topdown2d-ac-cold.zip`  (`ac.mod/1`, `ac.host.table/5` & `/6`, `.acmod.dll/.json/.ac-assets.json`)
      * `topdown2d-a2r-cold.zip` (`a2r.mod/1`, `ace-a2x-rust` -> `rustc` cdylib, `.a2rmod.dll/.json/.a2r-assets.json`, ZERO intermediate `.rs`)
    Each ZIP embeds verbatim UI058 `main.at` + `atlas.png` + `package.json`
    provenance (exact SHAs, SDK overlay digest, ABI/provider, AG023 integration
    commands, per-file SHA-256 table). Zero producer repo, target, or network
    required at B-side runtime.
  - With `--verify-b`, extracts BOTH ZIPs into fresh producer-free directories
    `B-ac` and `B-a2r` under `--out`, checks every extracted file SHA-256,
    confirms zero `.rs` / producer leakage, runs the precompiled zero-compile
    daily suites (`plan103_t03_ac_full` and `plan103_t04_a2r_full`) directly
    against the extracted cold B directories (including 20 fresh Runs, real wgpu
    GPU, V-T5, touch 2:1, changed-speed v2, corrupt/alt-SHA/tampered-manifest/
    tampered-DLL/missing-asset refusal and same-entry recovery), runs legacy
    controls (`verify_plan058.py --controls`), and writes
    `dual-backend-receipt.json`.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
import zipfile
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parent
DRIVER_DIR = TOOLS_DIR.parent
REPO_ROOT = DRIVER_DIR.parents[1]

VERBATIM_MAIN_AT = DRIVER_DIR / "fixtures" / "plan058" / "topdown-node" / "main.at"
VERBATIM_MAIN_AT_SHA256 = "d39b786ee9850114029e7d0f6938dd5d3bc4f11857968d7c6f8d5ee4dfe357e6"
VERBATIM_ATLAS_PNG = (
    REPO_ROOT
    / "experimental"
    / "autographics-node2d-pilot"
    / "fixtures"
    / "sprites2d"
    / "assets"
    / "95a08525ebe48c2423f04ecb8105965109c5a1c6b55fb6d15c154f3338a5bbb1.png"
)
VERBATIM_ATLAS_SHA256 = "95a08525ebe48c2423f04ecb8105965109c5a1c6b55fb6d15c154f3338a5bbb1"
OVERLAY_JSON = DRIVER_DIR / "sdk" / "overlay" / "overlay.json"
FIXED_ZIP_TIME = (2026, 12, 3, 0, 0, 0)

AC_MODULES = [
    "ac-ui058-player",
    "ac-ui058-load-missing",
    "ac-ui058-frame-after-despawn",
    "ac-ui058-sweep-only",
    "ac-ui058-peek",
    "ac-ui058-v2",
    "ac-touch-player",
    "ac-touch-target",
    "ac-touch-disabled",
]

A2R_MODULES = [
    "a2r-ui058-player",
    "a2r-ui058-load-missing",
    "a2r-ui058-frame-after-despawn",
    "a2r-ui058-sweep-only",
    "a2r-ui058-peek",
    "a2r-ui058-v2",
    "a2r-touch-player",
    "a2r-touch-target",
    "a2r-touch-disabled",
]


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def git_rev_parse(repo: Path) -> str:
    res = subprocess.run(
        ["git", "-C", str(repo), "rev-parse", "--short=10", "HEAD"],
        capture_output=True,
        text=True,
        check=True,
    )
    return res.stdout.strip()


def zip_add_bytes(zf: zipfile.ZipFile, arcname: str, data: bytes) -> None:
    info = zipfile.ZipInfo(arcname, date_time=FIXED_ZIP_TIME)
    info.compress_type = zipfile.ZIP_DEFLATED
    info.external_attr = 0o644 << 16
    zf.writestr(info, data)


def verify_sdk_and_inputs() -> dict[str, str]:
    main_sha = sha256_file(VERBATIM_MAIN_AT)
    if main_sha != VERBATIM_MAIN_AT_SHA256:
        raise RuntimeError(f"verbatim main.at SHA mismatch: {main_sha}")
    atlas_sha = sha256_file(VERBATIM_ATLAS_PNG)
    if atlas_sha != VERBATIM_ATLAS_SHA256:
        raise RuntimeError(f"verbatim atlas.png SHA mismatch: {atlas_sha}")
    overlay_sha = sha256_file(OVERLAY_JSON)
    overlay_doc = json.loads(OVERLAY_JSON.read_text(encoding="utf-8"))
    auto_lang_rev = overlay_doc.get("source_rev") or overlay_doc.get("rev") or "534855a917"

    res = subprocess.run(
        [sys.executable, "-I", str(TOOLS_DIR / "prepare_sdk.py"), "--verify-only"],
        cwd=str(DRIVER_DIR),
        capture_output=True,
        text=True,
    )
    if res.returncode != 0:
        raise RuntimeError(f"prepare_sdk.py --verify-only failed:\n{res.stdout}\n{res.stderr}")
    print(f"PASS SDK verify: {res.stdout.strip()}")
    return {
        "auto_ui_commit": git_rev_parse(REPO_ROOT),
        "auto_lang_overlay_rev": str(auto_lang_rev),
        "sdk_overlay_json_sha256": overlay_sha,
        "verbatim_main_at_sha256": main_sha,
        "verbatim_atlas_sha256": atlas_sha,
    }


def package_backend(
    backend: str,
    prebuilt_dir: Path,
    out_zip: Path,
    provenance: dict[str, str],
) -> dict:
    assert backend in ("ac", "a2r")
    manifest_path = prebuilt_dir / "manifest.json"
    if not manifest_path.is_file():
        raise RuntimeError(f"missing {manifest_path}")
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if manifest.get("verbatim_main_at_sha256") != VERBATIM_MAIN_AT_SHA256:
        raise RuntimeError(f"{backend} manifest verbatim_main_at_sha256 mismatch")
    if manifest.get("verbatim_atlas_sha256") != VERBATIM_ATLAS_SHA256:
        raise RuntimeError(f"{backend} manifest verbatim_atlas_sha256 mismatch")

    module_names = AC_MODULES if backend == "ac" else A2R_MODULES
    file_entries: list[tuple[str, bytes]] = []
    file_hashes: dict[str, str] = {}

    def record(arcname: str, data: bytes) -> None:
        digest = hashlib.sha256(data).hexdigest()
        file_entries.append((arcname, data))
        file_hashes[arcname] = digest

    record("project/fixtures/main.at", VERBATIM_MAIN_AT.read_bytes())
    record("project/assets/atlas.png", VERBATIM_ATLAS_PNG.read_bytes())
    record("modules/manifest.json", manifest_path.read_bytes())

    for name in module_names:
        mdir = prebuilt_dir / name
        if backend == "ac":
            required = ["main.acmod.dll", "main.acmod.json", "main.ac-assets.json"]
            receipt = json.loads((mdir / "main.acmod.json").read_text(encoding="utf-8"))
            expected_dll_sha = receipt["module"]["sha256"]
            dll_sha = sha256_file(mdir / "main.acmod.dll")
            if dll_sha != expected_dll_sha:
                raise RuntimeError(f"{name} DLL SHA mismatch: {dll_sha} != {expected_dll_sha}")
        else:
            receipt = json.loads((mdir / "main.a2rmod.json").read_text(encoding="utf-8"))
            dll_file = receipt["module"]["file"]
            required = [dll_file, "main.a2rmod.json", "main.a2r-assets.json"]
            expected_dll_sha = receipt["module"]["sha256"]
            dll_sha = sha256_file(mdir / dll_file)
            if dll_sha != expected_dll_sha:
                raise RuntimeError(f"{name} DLL SHA mismatch: {dll_sha} != {expected_dll_sha}")

        for fname in required:
            if fname.endswith(".rs"):
                raise RuntimeError(f"intermediate .rs forbidden in cold bundle: {name}/{fname}")
            fpath = mdir / fname
            if not fpath.is_file():
                raise RuntimeError(f"missing cold bundle artifact: {fpath}")
            record(f"modules/{name}/{fname}", fpath.read_bytes())

    package_doc = {
        "schema": "autographics.plan103.cold-bundle/1",
        "backend": backend,
        "module_abi": "ac.mod/1" if backend == "ac" else "a2r.mod/1",
        "host_table_abi": (
            ["ac.host.table/5", "ac.host.table/6"]
            if backend == "ac"
            else ["a2r.mod/1", "a2r.hook.result.v1", "age.a2r.assets/1"]
        ),
        "ag023_alignment": {
            "age_examples_baseline_commit": "a6232e5",
            "public_tools": [
                "examples/m3/topdown-2d/tools/run.py",
                "examples/m3/topdown-2d/tools/verify.py",
                "examples/m3/topdown-2d/tools/package.py",
            ],
            "verify_zero_compile_cmd": (
                "PLAN103_AC_PREBUILT=<B>/modules cargo test --test plan103_t03_ac_full -- --test-threads=1 --nocapture"
                if backend == "ac"
                else "PLAN103_A2R_PREBUILT=<B>/modules cargo test --test plan103_t04_a2r_full -- --test-threads=1 --nocapture"
            ),
            "prebuild_cmd": (
                "ACE_TEXT_RUNTIME_LIB=<ac_text_runtime.lib> PLAN103_AC_PREBUILT=<out> cargo test --test plan103_t03_ac_full p103_prepare_ac_modules -- --ignored --nocapture"
                if backend == "ac"
                else "PLAN103_A2R_PREBUILT=<out> cargo test --test plan103_t04_a2r_full p103_prepare_a2r_modules -- --ignored --nocapture"
            ),
        },
        "provenance": provenance,
        "runtime_metadata": {
            "rustc_version": manifest.get("rustc_version", ""),
            "runtime_lib": manifest.get("runtime_lib", ""),
            "static_over32_refusal": manifest.get("static_over32_refusal", ""),
        },
        "files": file_hashes,
    }
    pkg_bytes = json.dumps(package_doc, indent=2, sort_keys=True).encode("utf-8")

    out_zip.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(out_zip, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        for arcname, data in sorted(file_entries, key=lambda kv: kv[0]):
            zip_add_bytes(zf, arcname, data)
        zip_add_bytes(zf, "package.json", pkg_bytes)

    zip_sha = sha256_file(out_zip)
    print(
        f"PASS package {backend}: {out_zip.name} ({out_zip.stat().st_size} B, "
        f"{len(file_entries) + 1} files, sha256={zip_sha[:16]}...)"
    )
    return {
        "zip_path": str(out_zip),
        "zip_sha256": zip_sha,
        "zip_bytes": out_zip.stat().st_size,
        "file_count": len(file_entries) + 1,
        "module_abi": package_doc["module_abi"],
    }


def extract_and_verify_b(
    backend: str,
    zip_path: Path,
    b_dir: Path,
    target_dir: Path,
) -> dict:
    if b_dir.exists():
        shutil.rmtree(b_dir)
    b_dir.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(zip_path, "r") as zf:
        zf.extractall(b_dir)

    # Confirm zero intermediate .rs files and exact SHA-256 match for every extracted file.
    rs_leaks = [p for p in b_dir.rglob("*.rs")]
    if rs_leaks:
        raise RuntimeError(f"{backend} cold B dir leaked .rs files: {rs_leaks}")

    pkg_doc = json.loads((b_dir / "package.json").read_text(encoding="utf-8"))
    for rel, expected_sha in pkg_doc["files"].items():
        actual_sha = sha256_file(b_dir / rel)
        if actual_sha != expected_sha:
            raise RuntimeError(f"{backend} B-side SHA mismatch for {rel}: {actual_sha} != {expected_sha}")

    # Run the zero-compile daily test target directly against extracted B-dir modules!
    env = os.environ.copy()
    env["CARGO_TARGET_DIR"] = str(target_dir)
    if backend == "ac":
        env["PLAN103_AC_PREBUILT"] = str((b_dir / "modules").resolve())
        test_target = "plan103_t03_ac_full"
    else:
        env["PLAN103_A2R_PREBUILT"] = str((b_dir / "modules").resolve())
        test_target = "plan103_t04_a2r_full"

    t0 = time.monotonic()
    res = subprocess.run(
        [
            "cargo",
            "test",
            "--locked",
            "--offline",
            "--test",
            test_target,
            "--",
            "--test-threads=1",
            "--nocapture",
        ],
        cwd=str(DRIVER_DIR),
        env=env,
        capture_output=True,
        text=True,
    )
    elapsed_ms = int((time.monotonic() - t0) * 1000)
    if res.returncode != 0:
        raise RuntimeError(
            f"{backend} B-side verification failed (exit {res.returncode}):\n"
            f"{res.stdout[-2000:]}\n{res.stderr[-2000:]}"
        )
    summary_line = next(
        (ln.strip() for ln in res.stdout.splitlines() if ln.strip().startswith("test result:")),
        "",
    )
    print(f"PASS verify-b {backend}: {summary_line} ({elapsed_ms}ms, dir={b_dir})")
    return {
        "b_dir": str(b_dir),
        "verified_files": len(pkg_doc["files"]),
        "rs_leaks": 0,
        "test_target": test_target,
        "test_summary": summary_line,
        "elapsed_ms": elapsed_ms,
    }


def run_legacy_controls(target_dir: Path) -> dict:
    env = os.environ.copy()
    env["CARGO_TARGET_DIR"] = str(target_dir)
    t0 = time.monotonic()
    res = subprocess.run(
        [sys.executable, "-I", str(TOOLS_DIR / "verify_plan058.py"), "--controls"],
        cwd=str(DRIVER_DIR),
        env=env,
        capture_output=True,
        text=True,
    )
    elapsed_ms = int((time.monotonic() - t0) * 1000)
    if res.returncode != 0:
        raise RuntimeError(f"verify_plan058.py --controls failed:\n{res.stdout}\n{res.stderr}")
    tail = [ln.strip() for ln in res.stdout.splitlines() if ln.strip()][-1]
    print(f"PASS legacy controls: {tail} ({elapsed_ms}ms)")
    return {"summary": tail, "elapsed_ms": elapsed_ms}


def main() -> int:
    ap = argparse.ArgumentParser(description="PLAN-103 T-05 dual-backend cold packager & B-side verifier")
    ap.add_argument("--ac-prebuilt", type=Path, default=Path("D:/autostack/plan-artifacts/plan-103/ac-prebuilt"))
    ap.add_argument("--a2r-prebuilt", type=Path, default=Path("D:/autostack/plan-artifacts/plan-103/a2r-prebuilt"))
    ap.add_argument("--out", type=Path, default=Path("D:/autostack/plan-artifacts/plan-103/ag023-cold-bundles"))
    ap.add_argument(
        "--target-dir",
        type=Path,
        default=Path(os.environ.get("CARGO_TARGET_DIR", str(DRIVER_DIR / "target"))),
    )
    ap.add_argument("--package", action="store_true", help="Build AC and A2R offline cold ZIP bundles")
    ap.add_argument("--verify-b", action="store_true", help="Extract both ZIPs to fresh B dirs and verify zero-compile suites")
    ap.add_argument("--controls", action="store_true", help="Also run verify_plan058.py --controls")
    args = ap.parse_args()

    if not (args.package or args.verify_b or args.controls):
        args.package = True
        args.verify_b = True
        args.controls = True

    provenance = verify_sdk_and_inputs()
    out_dir = args.out.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    ac_zip = out_dir / "topdown2d-ac-cold.zip"
    a2r_zip = out_dir / "topdown2d-a2r-cold.zip"

    receipt: dict = {"provenance": provenance, "packages": {}, "verify_b": {}}

    if args.package:
        receipt["packages"]["ac"] = package_backend("ac", args.ac_prebuilt, ac_zip, provenance)
        receipt["packages"]["a2r"] = package_backend("a2r", args.a2r_prebuilt, a2r_zip, provenance)

    if args.verify_b:
        receipt["verify_b"]["ac"] = extract_and_verify_b("ac", ac_zip, out_dir / "B-ac", args.target_dir)
        receipt["verify_b"]["a2r"] = extract_and_verify_b("a2r", a2r_zip, out_dir / "B-a2r", args.target_dir)

    if args.controls:
        receipt["legacy_controls"] = run_legacy_controls(args.target_dir)

    receipt_path = out_dir / "dual-backend-receipt.json"
    receipt_path.write_text(json.dumps(receipt, indent=2, sort_keys=True), encoding="utf-8")
    print(f"PASS PLAN-103 T-05 dual-backend receipt written to {receipt_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
