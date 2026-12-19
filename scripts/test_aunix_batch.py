#!/usr/bin/env python3
"""Unit & negative-control tests for UI-266 Spark batch delivery scripts."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import build_aunix_batch as batch
import prepare_autoui_linux as prep


def _sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class TestAunixBatch(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="ui266_test_")
        self.root = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def _make_inputs(self, components: list[dict], *, extra: dict | None = None) -> Path:
        data = {
            "schema": batch.INPUTS_SCHEMA,
            "batch_id": "test-batch-1",
            "repos": {
                "auto-ui": {"root": str(self.root / "auto-ui"), "rev": "a" * 40, "cargo_lock_sha256": None}
            },
            "components": components,
        }
        if extra:
            data.update(extra)
        p = self.root / "inputs.json"
        p.write_text(json.dumps(data, indent=2), encoding="utf-8")
        return p

    def _write_fake_candidate(self, cand: Path, *, ok: bool = True, batch_id: str = "gen1") -> Path:
        (cand / "tools/normal").mkdir(parents=True, exist_ok=True)
        tm = cand / "tools/normal/manifest.json"
        tm.write_text(json.dumps({"ok": True}), encoding="utf-8")
        (cand / "apps/counter/counter").mkdir(parents=True, exist_ok=True)
        pm = cand / "apps/counter/counter/package-manifest.json"
        pm.write_text(json.dumps({"app_id": "counter"}), encoding="utf-8")
        pm_sha = _sha256_bytes(pm.read_bytes())
        rel = cand / "apps/counter/counter.release.json"
        rel.write_text(json.dumps({"app_id": "counter", "manifest_sha256": pm_sha}), encoding="utf-8")
        rel_sha = _sha256_bytes(rel.read_bytes())

        manifest = {
            "schema": batch.BATCH_MANIFEST_SCHEMA,
            "batch_id": batch_id,
            "components": {
                "normal": {
                    "kind": "tools-normal",
                    "required": True,
                    "status": "ok" if ok else "failed",
                    "manifest_rel": "tools/normal/manifest.json",
                    "manifest_sha256": _sha256_bytes(tm.read_bytes()),
                },
                "counter": {
                    "kind": "a2r-app",
                    "required": True,
                    "status": "ok",
                    "manifest_rel": "apps/counter/counter/package-manifest.json",
                    "manifest_sha256": pm_sha,
                    "release_rel": "apps/counter/counter.release.json",
                    "release_sha256": rel_sha,
                },
            },
        }
        (cand / "batch-manifest.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
        return cand

    # --- prepare_autoui_linux.py tests ---

    def test_01_prepare_validate_output_paths_and_x1x2_fail_closed(self) -> None:
        ws = self.root / "ws"
        ws.mkdir()
        out = self.root / "out"
        work = self.root / "work"
        prep.validate_output_paths(out, work, ws)
        with self.assertRaises(ValueError):
            prep.validate_output_paths(Path("/"), work, ws)
        with self.assertRaises(ValueError):
            prep.validate_output_paths(ws, work, ws)
        with self.assertRaises(ValueError):
            prep.validate_output_paths(work / "sub", work, ws)
        sym = self.root / "sym"
        sym.symlink_to(out)
        with self.assertRaises(ValueError):
            prep.validate_output_paths(sym, work, ws)

        with self.assertRaises(ValueError):
            prep.resolve_cross_env(ws, Path("/usr/bin/true"), work, self.root / "sdk")

    def test_02_verify_ui980_bundle_rejects_mismatched_rustc_stamp(self) -> None:
        ui980 = self.root / "bundle/ui980"
        out = ui980 / "out"
        out.mkdir(parents=True)
        (out / "libf0_text_provider.so").write_bytes(b"\x7fELF\x02\x01" + b"\x00" * 12 + b"\x3e\x00")
        (out / "libf0_text_provider.a").write_bytes(b"!<arch>\n")
        (out / "f0-build-stamp.txt").write_text("prov\nshim\nrustc 1.99.0\n", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "rustc identity mismatch"):
            prep.verify_ui980_bundle(ui980, "rustc 1.100.1")

    def test_03_clean_host_env_strips_cross_vars(self) -> None:
        fake_env = {
            "PATH": "/usr/bin",
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER": "/bad/zig-ld",
            "OPENSSL_LIB_DIR": "/bad/sdk/lib",
            "RUSTFLAGS": "-C link-arg=-lbad",
        }
        with mock.patch.dict("os.environ", fake_env, clear=True):
            cleaned = prep._clean_host_env()
        self.assertEqual(cleaned["PATH"], "/usr/bin")
        self.assertNotIn("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER", cleaned)
        self.assertNotIn("OPENSSL_LIB_DIR", cleaned)
        self.assertNotIn("RUSTFLAGS", cleaned)

    # --- build_aunix_batch.py tests ---

    def test_04_inputs_validation_rejects_forbidden_cmd_and_duplicates(self) -> None:
        bad_cmd = self._make_inputs(
            [{"id": "normal", "kind": "tools-normal", "required": True, "cmd": "rm -rf /"}]
        )
        with self.assertRaisesRegex(ValueError, "Forbidden executable field"):
            batch.load_and_validate_inputs(bad_cmd, verify_repos=False)

        dup_app = self._make_inputs(
            [
                {"id": "c1", "kind": "a2r-app", "required": True, "app_id": "counter", "project": "examples/ui/002-counter"},
                {"id": "c2", "kind": "a2r-app", "required": True, "app_id": "counter", "project": "examples/ui/002-counter"},
            ]
        )
        with self.assertRaisesRegex(ValueError, "Duplicate a2r-app app_id"):
            batch.load_and_validate_inputs(dup_app, verify_repos=False)

        bad_kind = self._make_inputs([{"id": "x", "kind": "arbitrary-script", "required": True}])
        with self.assertRaisesRegex(ValueError, "Unsupported component kind"):
            batch.load_and_validate_inputs(bad_kind, verify_repos=False)

    def test_05_verify_batch_candidate_rejects_tamper_and_missing_required(self) -> None:
        cand = self._write_fake_candidate(self.root / "cand-ok", ok=True)
        v = batch.verify_batch_candidate(cand)
        self.assertTrue(v["verified"])
        self.assertEqual(v["components_ok"], ["counter", "normal"])

        # Tamper sub-manifest
        (cand / "tools/normal/manifest.json").write_text('{"tampered": true}', encoding="utf-8")
        with self.assertRaisesRegex(RuntimeError, "manifest SHA-256 mismatch"):
            batch.verify_batch_candidate(cand)

        # Missing required component blocks batch
        cand_fail = self._write_fake_candidate(self.root / "cand-fail", ok=False)
        with self.assertRaisesRegex(RuntimeError, "Required components failed/missing"):
            batch.verify_batch_candidate(cand_fail)

    def test_06_atomic_switch_current_preserves_prior_on_promote_or_index_fail(self) -> None:
        cur_root = self.root / "current"
        gen1 = self._write_fake_candidate(self.root / "gen1", ok=True, batch_id="gen1")
        gen2 = self._write_fake_candidate(self.root / "gen2", ok=True, batch_id="gen2")

        idx1 = batch.atomic_switch_current(cur_root, gen1)
        self.assertEqual(idx1["batch_id"], "gen1")
        before_bytes = (cur_root / "current.json").read_bytes()

        for fault in ("promote", "index"):
            with self.assertRaisesRegex(RuntimeError, "Injected"):
                batch.atomic_switch_current(cur_root, gen2, inject_fail=fault)
            self.assertEqual((cur_root / "current.json").read_bytes(), before_bytes)

        idx2 = batch.atomic_switch_current(cur_root, gen2)
        self.assertEqual(idx2["batch_id"], "gen2")

    def test_07_build_batch_blocks_release_when_required_component_fails(self) -> None:
        inputs = self._make_inputs(
            [
                {"id": "normal", "kind": "tools-normal", "required": True},
                {"id": "counter", "kind": "a2r-app", "required": True, "app_id": "counter", "project": "examples/ui/002-counter"},
            ]
        )
        cur_root = self.root / "current"
        gen1 = self._write_fake_candidate(self.root / "gen1", ok=True, batch_id="gen1")
        batch.atomic_switch_current(cur_root, gen1)
        before_bytes = (cur_root / "current.json").read_bytes()

        with mock.patch.object(batch.pkg_mod, "build_verified_host_tool", return_value=Path("/fake/emit")), \
             mock.patch.object(batch.prep_mod, "prepare_tools_bundle", side_effect=RuntimeError("boom")):
            with self.assertRaisesRegex(RuntimeError, "required components failed"):
                batch.build_batch(
                    inputs_path=inputs,
                    out_dir=self.root / "cand-bad",
                    work_dir=self.root / "work-bad",
                    zig=Path("/usr/bin/true"),
                    sysroot=self.root / "sdk",
                    toolchain=self.root / "tc.json",
                    sdk_sha256="a" * 64,
                    ui_root=self.root / "ui",
                    current_root=cur_root,
                    verify_repos=False,
                )
        self.assertEqual((cur_root / "current.json").read_bytes(), before_bytes)


if __name__ == "__main__":
    unittest.main()
