#!/usr/bin/env python3
"""Unit & negative-control tests for scripts/aunix_wayland_suite.py (UI-263 §5.4 / V-05)."""

from __future__ import annotations

import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import aunix_wayland_suite as suite


def _minimal_elf64(e_machine: int) -> bytes:
    e_ident = b"\x7fELF" + bytes([2, 1, 1, 0]) + b"\x00" * 8
    return e_ident + struct.pack(
        "<HHIQQQIHHHHHH",
        3,          # ET_DYN
        e_machine,
        1, 0, 0, 0, 0,
        64, 56, 0, 64, 0, 0,
    )


def _write_bundle(root: Path, tool_bytes: bytes, auto_bytes: bytes) -> tuple[Path, str]:
    (root / "bin").mkdir(parents=True, exist_ok=True)
    tool_p = root / "bin" / "auto-ui-tool"
    auto_p = root / "bin" / "auto"
    tool_p.write_bytes(tool_bytes)
    auto_p.write_bytes(auto_bytes)
    manifest = {
        "files": {
            "bin/auto-ui-tool": {"size": len(tool_bytes), "sha256": suite.sha256_file(tool_p)},
            "bin/auto": {"size": len(auto_bytes), "sha256": suite.sha256_file(auto_p)},
        }
    }
    mpath = root / "manifest.json"
    mpath.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return root, suite.sha256_file(mpath)


class TestAunixWaylandSuite(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="aunix_wl_test_")
        self.root = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def test_01_admit_bundle_rejects_tampered_manifest_and_file(self) -> None:
        bundle, good_sha = _write_bundle(self.root / "b1", _minimal_elf64(0x3E), _minimal_elf64(0x3E))
        suite.admit_bundle(bundle, good_sha)
        with self.assertRaises(RuntimeError) as ctx:
            suite.admit_bundle(bundle, "0" * 64)
        self.assertIn("manifest SHA-256 mismatch", str(ctx.exception))

        (bundle / "bin" / "auto-ui-tool").write_bytes(_minimal_elf64(0x3E) + b"\x00")
        with self.assertRaises(RuntimeError) as ctx2:
            suite.admit_bundle(bundle, good_sha)
        self.assertIn("SHA-256 mismatch", str(ctx2.exception))

    def test_02_false_accept_fails_negative_control_with_assertion_error(self) -> None:
        bundle, _ = _write_bundle(self.root / "b2", _minimal_elf64(0x3E), _minimal_elf64(0x3E))
        with mock.patch.object(suite, "admit_bundle", return_value={}):
            with self.assertRaises(AssertionError) as ctx:
                suite.check_tampered_manifest_rejected(bundle)
            self.assertIn("tampered manifest SHA-256 was accepted", str(ctx.exception))

    def test_03_self_consistent_arm64_bundle_rejected_statically_before_ldd(self) -> None:
        arm64_real = Path("/usr/bin/true")
        self.assertTrue(arm64_real.is_file())
        self.assertFalse(suite.is_elf64_x86_64(arm64_real))

        bundle, _ = _write_bundle(self.root / "b3", _minimal_elf64(0x3E), _minimal_elf64(0x3E))
        ldd_calls: list[list[str]] = []

        def fake_check_output(argv, *args, **kwargs):
            if argv and Path(argv[0]).name == "ldd":
                ldd_calls.append(list(argv))
            raise AssertionError(f"Unexpected subprocess call before static arch gate: {argv}")

        with mock.patch.object(subprocess, "check_output", side_effect=fake_check_output), \
             mock.patch.object(suite, "find_nix_tool", side_effect=lambda name, _pat: f"/usr/bin/{name}"):
            res = suite.verify_wrong_arch_bundle_copy(bundle, arm64_real, self.root / "work", [])
        self.assertTrue(res["rejected"])
        self.assertIn("Wrong ELF architecture", res["detail"])
        self.assertEqual(ldd_calls, [], "ldd must never be invoked on wrong-arch ELF")

    def test_04_x86_64_binary_with_x11_needed_is_rejected(self) -> None:
        bundle, _ = _write_bundle(self.root / "b4", _minimal_elf64(0x3E), _minimal_elf64(0x3E))

        def fake_check_output(argv, *args, **kwargs):
            cmd = Path(argv[0]).name
            flag = argv[1] if len(argv) > 1 else ""
            if cmd == "file":
                return "ELF 64-bit LSB pie executable, x86-64"
            if cmd == "readelf" and flag == "-h":
                return "  Machine:                           Advanced Micro Devices X86-64\n"
            if cmd == "readelf" and flag == "-d":
                return " 0x0000000000000001 (NEEDED)             Shared library: [libX11.so.6]\n"
            if cmd == "ldd":
                return "\tlibc.so.6 => /lib/libc.so.6 (0x0)\n"
            if cmd == "nm":
                return ""
            if cmd == "strings":
                return ""
            return ""

        with mock.patch.object(subprocess, "check_output", side_effect=fake_check_output), \
             mock.patch.object(suite, "find_nix_tool", side_effect=lambda name, _pat: f"/usr/bin/{name}"):
            with self.assertRaises(RuntimeError) as ctx:
                suite.run_elf_checks(bundle, [])
        self.assertIn("Forbidden X11 reference", str(ctx.exception))
        self.assertIn("libX11.so.6", str(ctx.exception))

    def test_05_missing_wayland_rejects_vm_retired_false_pass(self) -> None:
        with self.assertRaises(RuntimeError) as ctx:
            suite.validate_missing_wayland_result(
                1,
                "",
                "VM UI error: ace.ui/vm-retired: legacy VM dynamic UI is retired; use AUTO_UI_ENGINE=ace|a2r|ac",
            )
        self.assertIn("ace.ui/vm-retired", str(ctx.exception))

        res = suite.validate_missing_wayland_result(
            101,
            "",
            "Error: EventLoopError: neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set",
        )
        self.assertTrue(res["rejected"])
        self.assertEqual(res["exit_code"], 101)
        self.assertIn("WAYLAND_DISPLAY", res["detail"])


if __name__ == "__main__":
    unittest.main()
