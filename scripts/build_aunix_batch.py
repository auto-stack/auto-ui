#!/usr/bin/env python3
"""Batch cross-delivery orchestrator for Aunix x86-64 (UI-266 / X4).

Orchestrates ONLY approved internal entry points:
- `prepare_autoui_linux.prepare_tools_bundle` (normal & `--checked-av` + `ui980`)
- `build_aunix_a2r_package.build_a2r_package` (with shared verified host tool)

Never executes arbitrary commands from `--inputs` JSON. Enforces independent
sub-manifest / release SHA-256 verification and atomic batch switching with
byte-for-byte rollback on any required-component, promote, or index failure.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import build_aunix_a2r_package as pkg_mod
import prepare_autoui_linux as prep_mod

INPUTS_SCHEMA = "auto.aunix-batch-inputs/1"
BATCH_MANIFEST_SCHEMA = "auto.aunix-batch-manifest/1"
CURRENT_INDEX_SCHEMA = "auto.aunix-batch-current/1"
ALLOWED_COMPONENT_KINDS = ("tools-normal", "tools-checked-av", "a2r-app")
FORBIDDEN_KEYS = {"cmd", "command", "commands", "shell", "exec", "script", "args"}


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def dir_size_bytes(path: Path) -> int:
    if not path.exists():
        return 0
    total = 0
    for p in path.rglob("*"):
        if p.is_file() and not p.is_symlink():
            total += p.stat().st_size
    return total


def _reject_forbidden_keys(obj, path: str = "$") -> None:
    if isinstance(obj, dict):
        for k, v in obj.items():
            if str(k).lower() in FORBIDDEN_KEYS:
                raise ValueError(f"Forbidden executable field {k!r} at {path}")
            _reject_forbidden_keys(v, f"{path}.{k}")
    elif isinstance(obj, list):
        for i, item in enumerate(obj):
            _reject_forbidden_keys(item, f"{path}[{i}]")


def _git_head(repo: Path) -> str:
    return subprocess.check_output(["git", "-C", str(repo), "rev-parse", "HEAD"], text=True).strip()


def load_and_validate_inputs(inputs_path: Path, *, verify_repos: bool = True) -> dict:
    """Validate batch inputs JSON schema, uniqueness, and repo/lock identities."""
    data = json.loads(inputs_path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise ValueError("Batch inputs must be a JSON object")
    _reject_forbidden_keys(data)
    if data.get("schema") != INPUTS_SCHEMA:
        raise ValueError(f"Unsupported batch inputs schema: {data.get('schema')!r} (expected {INPUTS_SCHEMA!r})")
    batch_id = data.get("batch_id")
    if not batch_id or not isinstance(batch_id, str):
        raise ValueError("Batch inputs require non-empty string 'batch_id'")

    repos = data.get("repos")
    if not isinstance(repos, dict) or not repos:
        raise ValueError("Batch inputs require non-empty object 'repos'")
    for rname, rmeta in repos.items():
        if not isinstance(rmeta, dict) or not rmeta.get("root") or not rmeta.get("rev"):
            raise ValueError(f"Repo entry {rname!r} requires 'root' and 'rev'")
        rpath = Path(rmeta["root"]).resolve()
        if verify_repos:
            if not rpath.is_dir():
                raise FileNotFoundError(f"Repo {rname!r} directory not found: {rpath}")
            actual_rev = _git_head(rpath)
            if actual_rev != rmeta["rev"]:
                raise RuntimeError(
                    f"Repo {rname!r} HEAD mismatch: expected {rmeta['rev']}, got {actual_rev}"
                )
            exp_lock = rmeta.get("cargo_lock_sha256")
            if exp_lock is not None:
                lock_file = rpath / "Cargo.lock"
                if not lock_file.is_file():
                    raise FileNotFoundError(f"Repo {rname!r} missing Cargo.lock: {lock_file}")
                actual_lock = sha256_file(lock_file)
                if actual_lock != exp_lock:
                    raise RuntimeError(
                        f"Repo {rname!r} Cargo.lock SHA-256 mismatch: expected {exp_lock}, got {actual_lock}"
                    )

    components = data.get("components")
    if not isinstance(components, list) or not components:
        raise ValueError("Batch inputs require non-empty list 'components'")

    seen_ids: set[str] = set()
    seen_app_ids: set[str] = set()
    for comp in components:
        if not isinstance(comp, dict):
            raise ValueError(f"Component entry must be an object: {comp!r}")
        cid = comp.get("id")
        kind = comp.get("kind")
        if not cid or not isinstance(cid, str):
            raise ValueError(f"Component missing non-empty 'id': {comp!r}")
        if cid in seen_ids:
            raise ValueError(f"Duplicate component id: {cid!r}")
        seen_ids.add(cid)
        if kind not in ALLOWED_COMPONENT_KINDS:
            raise ValueError(f"Unsupported component kind {kind!r} for {cid!r}; allowed={ALLOWED_COMPONENT_KINDS}")
        if "required" not in comp or not isinstance(comp["required"], bool):
            raise ValueError(f"Component {cid!r} requires boolean 'required'")
        if kind == "a2r-app":
            app_id = comp.get("app_id")
            project = comp.get("project")
            if not app_id or not isinstance(app_id, str):
                raise ValueError(f"a2r-app component {cid!r} requires non-empty 'app_id'")
            if not project or not isinstance(project, str):
                raise ValueError(f"a2r-app component {cid!r} requires non-empty 'project'")
            if app_id in seen_app_ids:
                raise ValueError(f"Duplicate a2r-app app_id: {app_id!r}")
            seen_app_ids.add(app_id)
    return data


def verify_batch_candidate(candidate_dir: Path) -> dict:
    """Independently verify every recorded component manifest & release SHA-256."""
    manifest_path = candidate_dir / "batch-manifest.json"
    if not manifest_path.is_file():
        raise FileNotFoundError(f"Missing batch-manifest.json in {candidate_dir}")
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if manifest.get("schema") != BATCH_MANIFEST_SCHEMA:
        raise ValueError(f"Unsupported batch manifest schema: {manifest.get('schema')!r}")

    components = manifest.get("components", {})
    if not components:
        raise ValueError("Batch manifest has no components")

    missing_required = []
    for cid, entry in components.items():
        if entry.get("status") != "ok":
            if entry.get("required"):
                missing_required.append(f"{cid}:{entry.get('status')}")
            continue
        kind = entry["kind"]
        if kind in ("tools-normal", "tools-checked-av"):
            sub_path = candidate_dir / entry["manifest_rel"]
            if not sub_path.is_file():
                raise FileNotFoundError(f"Component {cid} missing manifest: {sub_path}")
            actual = sha256_file(sub_path)
            if actual != entry["manifest_sha256"]:
                raise RuntimeError(
                    f"Component {cid} manifest SHA-256 mismatch: expected {entry['manifest_sha256']}, got {actual}"
                )
        elif kind == "a2r-app":
            pm_path = candidate_dir / entry["manifest_rel"]
            rel_path = candidate_dir / entry["release_rel"]
            for p in (pm_path, rel_path):
                if not p.is_file():
                    raise FileNotFoundError(f"Component {cid} missing package file: {p}")
            actual_pm = sha256_file(pm_path)
            actual_rel = sha256_file(rel_path)
            if actual_pm != entry["manifest_sha256"]:
                raise RuntimeError(
                    f"Component {cid} package-manifest SHA-256 mismatch: expected {entry['manifest_sha256']}, got {actual_pm}"
                )
            if actual_rel != entry["release_sha256"]:
                raise RuntimeError(
                    f"Component {cid} release SHA-256 mismatch: expected {entry['release_sha256']}, got {actual_rel}"
                )
            rel_obj = json.loads(rel_path.read_text(encoding="utf-8"))
            if rel_obj.get("manifest_sha256") != actual_pm:
                raise RuntimeError(
                    f"Component {cid} release.manifest_sha256 diverges from package-manifest.json"
                )

    if missing_required:
        raise RuntimeError(f"Required components failed/missing; batch cannot be promoted: {missing_required}")

    return {
        "verified": True,
        "batch_id": manifest["batch_id"],
        "batch_manifest_sha256": sha256_file(manifest_path),
        "components_ok": sorted(k for k, v in components.items() if v.get("status") == "ok"),
        "components_failed": sorted(k for k, v in components.items() if v.get("status") != "ok"),
    }


def atomic_switch_current(
    current_root: Path,
    candidate_dir: Path,
    *,
    inject_fail: str | None = None,
) -> dict:
    """Atomically point `current_root/current.json` to verified `candidate_dir`."""
    current_root.mkdir(parents=True, exist_ok=True)
    index_path = current_root / "current.json"
    prior_bytes = index_path.read_bytes() if index_path.is_file() else None

    verified = verify_batch_candidate(candidate_dir)
    if inject_fail == "promote":
        raise RuntimeError("Injected promote failure before current.json swap (prior index preserved)")

    new_index = {
        "schema": CURRENT_INDEX_SCHEMA,
        "batch_id": verified["batch_id"],
        "candidate_dir": str(candidate_dir.resolve()),
        "batch_manifest_sha256": verified["batch_manifest_sha256"],
        "components_ok": verified["components_ok"],
        "components_failed": verified["components_failed"],
    }
    tmp_path = current_root / f".current.json.tmp-{os.getpid()}"
    tmp_path.write_text(json.dumps(new_index, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    try:
        if inject_fail == "index":
            raise RuntimeError("Injected index write failure during current.json swap")
        os.replace(tmp_path, index_path)
    except Exception:
        if tmp_path.exists():
            tmp_path.unlink(missing_ok=True)
        if prior_bytes is not None:
            restore_tmp = current_root / f".current.json.restore-{os.getpid()}"
            restore_tmp.write_bytes(prior_bytes)
            os.replace(restore_tmp, index_path)
        raise

    return new_index


def build_batch(
    *,
    inputs_path: Path,
    out_dir: Path,
    work_dir: Path,
    zig: Path,
    sysroot: Path,
    toolchain: Path,
    sdk_sha256: str,
    ui_root: Path,
    only: str | None = None,
    current_root: Path | None = None,
    inject_fail: str | None = None,
    verify_repos: bool = True,
) -> dict:
    prep_mod.validate_output_paths(out_dir, work_dir, ui_root)
    if out_dir.exists() and any(out_dir.iterdir()):
        raise ValueError(f"Batch output directory must be empty/new (immutable candidate): {out_dir}")

    inputs = load_and_validate_inputs(inputs_path, verify_repos=verify_repos)
    out_dir.mkdir(parents=True, exist_ok=True)
    work_dir.mkdir(parents=True, exist_ok=True)

    man_meta = inputs["repos"].get("auto-man")
    man_root = Path(man_meta["root"]).resolve() if man_meta else None
    man_rev = man_meta["rev"] if man_meta else None

    t0 = time.monotonic()
    selected = inputs["components"]
    if only is not None:
        selected = [c for c in selected if c["id"] == only]
        if not selected:
            raise ValueError(f"--only component {only!r} not found in {inputs_path}")

    shared_host_tool: Path | None = None
    if any(c["kind"] == "a2r-app" for c in selected):
        shared_host_tool = pkg_mod.build_verified_host_tool(ui_root, work_dir / "host-emit-tool")

    results: dict[str, dict] = {}
    stage_timings: dict[str, float] = {}
    any_required_failed = False

    for comp in selected:
        cid = comp["id"]
        kind = comp["kind"]
        required = bool(comp["required"])
        tc0 = time.monotonic()
        try:
            if inject_fail == cid:
                raise RuntimeError(f"Injected component failure for {cid!r}")

            if kind in ("tools-normal", "tools-checked-av"):
                checked_av = kind == "tools-checked-av"
                comp_out = out_dir / "tools" / cid
                comp_work = work_dir / f"work-{cid}"
                summary = prep_mod.prepare_tools_bundle(
                    ui_root=ui_root,
                    out_dir=comp_out,
                    work_dir=comp_work,
                    zig=zig,
                    sysroot=sysroot,
                    toolchain=toolchain,
                    sdk_sha256=sdk_sha256,
                    offline_sdk=True,
                    checked_av=checked_av,
                    target_dir=work_dir / ("target-ui-checked-av" if checked_av else "target-ui-normal"),
                    man_target_dir=work_dir / "target-man",
                    host_target_dir=work_dir / "host-ui980-tool",
                    man_root=man_root,
                    expected_man_rev=man_rev,
                )
                results[cid] = {
                    "kind": kind,
                    "required": required,
                    "status": "ok",
                    "manifest_rel": (comp_out / "manifest.json").relative_to(out_dir).as_posix(),
                    "manifest_sha256": summary["manifest_sha256"],
                    "files_count": summary["files_count"],
                    "disk_bytes": dir_size_bytes(comp_out),
                    "stage_seconds": summary["stage_seconds"],
                    "build_seconds": summary["build_seconds"],
                    "prepared_ui980": summary["prepared_ui980"],
                }
            elif kind == "a2r-app":
                app_id = comp["app_id"]
                proj_raw = Path(comp["project"])
                proj_dir = proj_raw if proj_raw.is_absolute() else (ui_root / proj_raw).resolve()
                comp_out = out_dir / "apps" / cid / app_id
                comp_work = work_dir / f"work-app-{cid}"
                summary = pkg_mod.build_a2r_package(
                    ws_root=ui_root,
                    project=proj_dir,
                    app_id=app_id,
                    out_dir=comp_out,
                    work_dir=comp_work,
                    sysroot=sysroot,
                    zig=zig,
                    toolchain=toolchain,
                    sdk_sha256=sdk_sha256,
                    services=comp.get("services") or [],
                    emitter=comp.get("emitter", "auto"),
                    target_dir=work_dir / "target-a2r-apps",
                    host_tool=shared_host_tool,
                )
                rel_path = Path(summary["release_out"])
                results[cid] = {
                    "kind": kind,
                    "required": required,
                    "app_id": app_id,
                    "status": "ok",
                    "emitter": summary.get("emitter"),
                    "manifest_rel": (comp_out / "package-manifest.json").relative_to(out_dir).as_posix(),
                    "manifest_sha256": summary["manifest_sha256"],
                    "release_rel": rel_path.relative_to(out_dir).as_posix(),
                    "release_sha256": sha256_file(rel_path),
                    "source_sha256": summary["source_sha256"],
                    "elf_sha256": summary["elf_sha256"],
                    "host_tool_sha256": summary["host_tool_sha256"],
                    "lockfile_audit": summary["lockfile_audit"],
                    "disk_bytes": dir_size_bytes(comp_out),
                    "build_seconds": round(time.monotonic() - tc0, 3),
                }
        except Exception as exc:
            results[cid] = {
                "kind": kind,
                "required": required,
                "status": "failed",
                "error": str(exc),
                "build_seconds": round(time.monotonic() - tc0, 3),
            }
            if required:
                any_required_failed = True
        stage_timings[cid] = round(time.monotonic() - tc0, 3)

    if only is not None:
        diag = {
            "mode": "diagnostic-only",
            "batch_id": inputs["batch_id"],
            "component": only,
            "result": results[only],
            "total_seconds": round(time.monotonic() - t0, 3),
        }
        (out_dir / "diagnostic-report.json").write_text(
            json.dumps(diag, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
        )
        if results[only]["status"] != "ok":
            raise RuntimeError(f"Diagnostic build failed for {only}: {results[only]['error']}")
        return diag

    manifest = {
        "schema": BATCH_MANIFEST_SCHEMA,
        "batch_id": inputs["batch_id"],
        "inputs_sha256": sha256_file(inputs_path),
        "repos": inputs["repos"],
        "sdk_manifest_sha256": sdk_sha256,
        "total_seconds": round(time.monotonic() - t0, 3),
        "candidate_disk_bytes": dir_size_bytes(out_dir),
        "stage_seconds": stage_timings,
        "components": results,
    }
    manifest_path = out_dir / "batch-manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    if any_required_failed:
        failed = [k for k, v in results.items() if v.get("required") and v.get("status") != "ok"]
        raise RuntimeError(f"Batch {inputs['batch_id']} incomplete; required components failed: {failed}")

    verified = verify_batch_candidate(out_dir)
    current_index = None
    if current_root is not None:
        current_index = atomic_switch_current(
            current_root,
            out_dir,
            inject_fail=inject_fail if inject_fail in ("promote", "index") else None,
        )

    return {
        "mode": "full-batch",
        "batch_id": inputs["batch_id"],
        "candidate_dir": str(out_dir),
        "batch_manifest_sha256": verified["batch_manifest_sha256"],
        "total_seconds": manifest["total_seconds"],
        "candidate_disk_bytes": manifest["candidate_disk_bytes"],
        "components_ok": verified["components_ok"],
        "components_failed": verified["components_failed"],
        "current_index": current_index,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Build and verify an Aunix x86-64 batch candidate (UI-266)")
    parser.add_argument("--inputs", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--work", required=True, type=Path)
    parser.add_argument("--zig", required=True, type=Path)
    parser.add_argument("--toolchain", required=True, type=Path)
    parser.add_argument("--sysroot", required=True, type=Path)
    parser.add_argument("--sdk-sha256", required=True)
    parser.add_argument("--only", default=None, help="Diagnostic single-component build (never publishes batch)")
    parser.add_argument("--current-root", default=None, type=Path, help="Optional isolated root holding current.json")
    parser.add_argument("--inject-fail", default=None, help="Fault injection: <component-id>, promote, or index")
    args = parser.parse_args()

    ui_root = Path(__file__).resolve().parents[1]
    res = build_batch(
        inputs_path=args.inputs.resolve(),
        out_dir=args.out.resolve(),
        work_dir=args.work.resolve(),
        zig=args.zig.resolve(),
        sysroot=args.sysroot.resolve(),
        toolchain=args.toolchain.resolve(),
        sdk_sha256=args.sdk_sha256,
        ui_root=ui_root,
        only=args.only,
        current_root=args.current_root.resolve() if args.current_root else None,
        inject_fail=args.inject_fail,
    )
    print(json.dumps(res, indent=2, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
