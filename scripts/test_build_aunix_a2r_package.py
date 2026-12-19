#!/usr/bin/env python3
"""Unit & negative-control tests for scripts/build_aunix_a2r_package.py (UI-265)."""

from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import build_aunix_a2r_package as pkg


class TestBuildAunixA2rPackage(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="ui265_test_")
        self.root = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def test_01_validate_output_paths_rejects_overlap_root_and_symlink(self) -> None:
        ws = self.root / "ws"
        ws.mkdir()
        out = self.root / "out"
        work = self.root / "work"
        pkg.validate_output_paths(out, work, ws)

        with self.assertRaises(ValueError):
            pkg.validate_output_paths(Path("/"), work, ws)
        with self.assertRaises(ValueError):
            pkg.validate_output_paths(ws, work, ws)
        with self.assertRaises(ValueError):
            pkg.validate_output_paths(out, out, ws)
        with self.assertRaises(ValueError):
            pkg.validate_output_paths(work / "nested", work, ws)

        sym = self.root / "sym-out"
        sym.symlink_to(out)
        with self.assertRaises(ValueError):
            pkg.validate_output_paths(sym, work, ws)

    def test_02_cli_help_keeps_backward_compat_and_new_flags(self) -> None:
        proc = subprocess.run(
            [sys.executable, "-B", str(SCRIPTS_DIR / "build_aunix_a2r_package.py"), "--help"],
            capture_output=True,
            text=True,
            check=True,
        )
        for flag in (
            "--project",
            "--app-id",
            "--out",
            "--work",
            "--sysroot",
            "--zig",
            "--toolchain",
            "--sdk-sha256",
            "--emitter",
            "--extra-link-lib",
            "--emit-mutations",
        ):
            self.assertIn(flag, proc.stdout)

    def test_03_missing_toolchain_or_sdk_sha_fails_closed_on_linux(self) -> None:
        ws = SCRIPTS_DIR.parent
        with self.assertRaises(ValueError):
            pkg.resolve_cross_env(
                ws,
                Path("/usr/bin/true"),
                self.root / "work",
                self.root / "sdk",
                toolchain=None,
                sdk_sha256=None,
            )
        with self.assertRaises(ValueError):
            pkg.resolve_cross_env(
                ws,
                Path("/usr/bin/true"),
                self.root / "work",
                self.root / "sdk",
                toolchain=self.root / "tc.json",
                sdk_sha256=None,
            )

    def test_04_prepare_inc2_variant_ignores_comments_and_requires_unique_match(self) -> None:
        src = self.root / "counter-src"
        (src / "src/front").mkdir(parents=True)
        (src / "pac.at").write_text('theme: "../../../packages/themes"\n', encoding="utf-8")
        (src / "src/front/app.at").write_text(
            "// Example: .Inc -> { .count += 1 }\n"
            "widget App {\n"
            "    on {\n"
            "        .Inc -> { .count += 1 }\n"
            "    }\n"
            "}\n",
            encoding="utf-8",
        )
        dst = self.root / "counter-inc2"
        info = pkg.prepare_inc2_variant(src, dst, SCRIPTS_DIR.parent)
        self.assertEqual(info["mutated_line"], 4)
        txt = (dst / "src/front/app.at").read_text(encoding="utf-8")
        self.assertIn("// Example: .Inc -> { .count += 1 }", txt)
        self.assertIn(".Inc -> { .count += 2 }", txt)
        self.assertEqual(txt.count(".count += 2"), 1)

        # Duplicate active arm must fail closed.
        (src / "src/front/app.at").write_text(
            ".Inc -> { .count += 1 }\n.Inc -> { .count += 1 }\n", encoding="utf-8"
        )
        with self.assertRaises(ValueError):
            pkg.prepare_inc2_variant(src, self.root / "dup", SCRIPTS_DIR.parent)

    def test_05_emit_v04_mutations_writes_all_10_cases_and_release(self) -> None:
        valid_pkg = self.root / "valid-pkg"
        (valid_pkg / "bin").mkdir(parents=True)
        (valid_pkg / "bin/autonix-counter").write_bytes(b"ELF")
        (valid_pkg / "package-manifest.json").write_text(
            json.dumps({"schema": "auto.app/1", "app_id": "counter", "entry": "bin/autonix-counter"}),
            encoding="utf-8",
        )
        rel = self.root / "counter.release.json"
        rel.write_text("{}", encoding="utf-8")
        mut_root = self.root / "mutations"
        pkg.emit_v04_mutations(valid_pkg, rel, mut_root)
        dirs = sorted(p.name for p in mut_root.iterdir() if p.is_dir())
        self.assertEqual(len(dirs), 10)
        self.assertTrue((mut_root / "counter.release.json").is_file())

    def test_06_resolve_cross_env_x1x2_appends_extra_link_lib(self) -> None:
        fake_cross = mock.MagicMock()
        fake_cross.target_env.return_value = {
            "env": {"CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS": "-C linker-flavor=gcc"},
            "unset": [],
            "fingerprint": "fp123",
        }
        fake_cross.merge_env.return_value = {
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS": "-C linker-flavor=gcc"
        }
        fake_sdk = mock.MagicMock()
        fake_sdk.target_env.return_value = {
            "env": {"OPENSSL_NO_VENDOR": "1"},
            "manifest_sha256": "sdk456",
        }
        with mock.patch.object(pkg, "_find_sibling_aunix_cross", return_value=Path("/fake/cross.py")), \
             mock.patch.object(pkg, "_load_module", side_effect=[fake_cross, fake_sdk]):
            env, meta = pkg.resolve_cross_env(
                SCRIPTS_DIR.parent,
                Path("/fake/zig"),
                self.root / "work",
                self.root / "sdk",
                toolchain=self.root / "tc.json",
                sdk_sha256="a" * 64,
                extra_link_lib="nonexistent_m35_lib",
            )
        self.assertEqual(meta["mode"], "x1x2")
        self.assertEqual(meta["toolchain_fingerprint"], "fp123")
        self.assertEqual(meta["sdk_manifest_sha256"], "sdk456")
        self.assertIn(
            "-C link-arg=-lnonexistent_m35_lib",
            env["CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS"],
        )

    def test_07_audit_lockfile_diff_allows_only_generated_app_and_a2r_biz(self) -> None:
        ws_lock = self.root / "ws.lock"
        gen_lock = self.root / "gen.lock"
        base = (
            '[[package]]\n'
            'name = "serde"\n'
            'version = "1.0.200"\n'
            'source = "registry+https://github.com/rust-lang/crates.io-index"\n\n'
        )
        ws_lock.write_text(base, encoding="utf-8")
        gen_lock.write_text(
            base
            + '[[package]]\nname = "a2r_biz"\nversion = "0.1.0"\n\n'
            + '[[package]]\nname = "autonix-counter"\nversion = "0.1.0"\n',
            encoding="utf-8",
        )
        audit = pkg._audit_lockfile_diff(ws_lock, gen_lock, "counter")
        self.assertEqual(audit["added_packages"], ["a2r_biz", "autonix-counter"])
        self.assertEqual(len(audit["workspace_lock_sha256"]), 64)
        self.assertEqual(len(audit["final_lock_sha256"]), 64)

    def test_08_audit_lockfile_diff_rejects_unexpected_add_or_version_change(self) -> None:
        ws_lock = self.root / "ws.lock"
        gen_bad_add = self.root / "gen_bad_add.lock"
        gen_bad_ver = self.root / "gen_bad_ver.lock"
        base = (
            '[[package]]\n'
            'name = "serde"\n'
            'version = "1.0.200"\n'
            'source = "registry+https://github.com/rust-lang/crates.io-index"\n\n'
        )
        ws_lock.write_text(base, encoding="utf-8")
        gen_bad_add.write_text(
            base + '[[package]]\nname = "evil-crate"\nversion = "0.9.9"\n',
            encoding="utf-8",
        )
        with self.assertRaisesRegex(RuntimeError, "unexpected added packages"):
            pkg._audit_lockfile_diff(ws_lock, gen_bad_add, "counter")

        gen_bad_ver.write_text(
            '[[package]]\n'
            'name = "serde"\n'
            'version = "1.0.201"\n'
            'source = "registry+https://github.com/rust-lang/crates.io-index"\n',
            encoding="utf-8",
        )
        with self.assertRaisesRegex(RuntimeError, "changed existing packages"):
            pkg._audit_lockfile_diff(ws_lock, gen_bad_ver, "counter")

    def test_09_resolve_cross_env_propagates_toolchain_and_sdk_errors(self) -> None:
        fake_cross = mock.MagicMock()
        fake_cross.target_env.side_effect = ValueError("toolchain fingerprint mismatch")
        fake_sdk = mock.MagicMock()
        with mock.patch.object(pkg, "_find_sibling_aunix_cross", return_value=Path("/fake/cross.py")), \
             mock.patch.object(pkg, "_load_module", side_effect=[fake_cross, fake_sdk]):
            with self.assertRaisesRegex(ValueError, "toolchain fingerprint mismatch"):
                pkg.resolve_cross_env(
                    SCRIPTS_DIR.parent, Path("/fake/zig"), self.root / "work", self.root / "sdk",
                    toolchain=self.root / "tc.json", sdk_sha256="a" * 64,
                )

        fake_cross2 = mock.MagicMock()
        fake_cross2.target_env.return_value = {"env": {}, "unset": [], "fingerprint": "fp"}
        fake_sdk2 = mock.MagicMock()
        fake_sdk2.target_env.side_effect = ValueError("SDK manifest SHA-256 mismatch")
        with mock.patch.object(pkg, "_find_sibling_aunix_cross", return_value=Path("/fake/cross.py")), \
             mock.patch.object(pkg, "_load_module", side_effect=[fake_cross2, fake_sdk2]):
            with self.assertRaisesRegex(ValueError, "SDK manifest SHA-256 mismatch"):
                pkg.resolve_cross_env(
                    SCRIPTS_DIR.parent, Path("/fake/zig"), self.root / "work", self.root / "sdk",
                    toolchain=self.root / "tc.json", sdk_sha256="b" * 64,
                )

    def test_10_audit_lockfile_diff_allows_rust_ui_app_only(self) -> None:
        ws_lock = self.root / "ws.lock"
        gen_lock = self.root / "gen.lock"
        base = (
            '[[package]]\n'
            'name = "serde"\n'
            'version = "1.0.200"\n'
            'source = "registry+https://github.com/rust-lang/crates.io-index"\n\n'
        )
        ws_lock.write_text(base, encoding="utf-8")
        gen_lock.write_text(
            base + '[[package]]\nname = "autonix-notes"\nversion = "0.1.0"\n',
            encoding="utf-8",
        )
        audit = pkg._audit_lockfile_diff(ws_lock, gen_lock, "notes")
        self.assertEqual(audit["added_packages"], ["autonix-notes"])

    def test_11_cargo_build_linux_bin_unlinks_stale_bin_and_touches_main(self) -> None:
        import os
        import time
        from unittest import mock

        crate_dir = self.root / "crate"
        main_rs = crate_dir / "src" / "main.rs"
        main_rs.parent.mkdir(parents=True)
        main_rs.write_text("fn main() {}\n", encoding="utf-8")
        old_ts = time.time() - 3600
        os.utime(main_rs, (old_ts, old_ts))

        target_dir = self.root / "target"
        release_dir = target_dir / pkg.TARGET / "release"
        deps_dir = release_dir / "deps"
        deps_dir.mkdir(parents=True)
        stale_bin = release_dir / "autonix-notes"
        stale_bin.write_bytes(b"stale")
        dep_marker = deps_dir / "libkeep.rlib"
        dep_marker.write_bytes(b"keep")

        seen: dict = {}

        def fake_run(cmd, cwd, env, capture_output, text, encoding, errors):
            seen["stale_exists_during_build"] = stale_bin.exists()
            seen["main_mtime_during_build"] = main_rs.stat().st_mtime
            stale_bin.write_bytes(b"fresh")
            stdout = json.dumps({
                "reason": "compiler-artifact",
                "executable": str(stale_bin),
                "target": {"name": "autonix-notes", "kind": ["bin"]},
            }) + "\n"
            return mock.Mock(returncode=0, stdout=stdout, stderr="")

        with mock.patch.object(pkg, "_relock_generated_crate_offline"), \
             mock.patch.object(pkg.subprocess, "run", side_effect=fake_run):
            elf_path, _, _ = pkg.cargo_build_linux_bin(crate_dir, target_dir, "autonix-notes", {})

        self.assertFalse(seen["stale_exists_during_build"])
        self.assertGreater(seen["main_mtime_during_build"], old_ts + 100)
        self.assertTrue(dep_marker.is_file())
        self.assertEqual(elf_path.read_bytes(), b"fresh")


if __name__ == "__main__":
    unittest.main()
