#!/usr/bin/env python3
"""Offline unit & V-01..V-04 negative-control suite for scripts/aunix_sdk.py (UI-264)."""

from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import aunix_sdk as sdk
import prepare_autoui_linux as prep


def _align8(value: int) -> int:
    return (value + 7) & ~7


def _make_elf64_shared_lib(
    *,
    e_machine: int = sdk.EM_X86_64,
    soname: str = "libssl.so.3",
    needed: tuple[str, ...] = ("libc.so.6",),
) -> bytes:
    """Build a minimal valid ELF64 ET_DYN shared library parseable by Python & GNU readelf."""
    dynstr = bytearray(b"\x00")
    soname_off = len(dynstr)
    dynstr.extend(soname.encode("ascii") + b"\x00")
    needed_offs = []
    for lib in needed:
        needed_offs.append(len(dynstr))
        dynstr.extend(lib.encode("ascii") + b"\x00")

    shstrtab = b"\x00.dynstr\x00.dynamic\x00.shstrtab\x00"
    shname_dynstr = 1
    shname_dynamic = shname_dynstr + len(".dynstr\x00")
    shname_shstrtab = shname_dynamic + len(".dynamic\x00")

    ehdr_size = 64
    phdr_size = 56 * 2
    dynstr_off = _align8(ehdr_size + phdr_size)
    dyn_off = _align8(dynstr_off + len(dynstr))

    dyn_entries = [
        (sdk.DT_SONAME, soname_off),
        *[(sdk.DT_NEEDED, off) for off in needed_offs],
        (5, dynstr_off),       # DT_STRTAB
        (10, len(dynstr)),     # DT_STRSZ
        (sdk.DT_NULL, 0),
    ]
    dyn_bytes = b"".join(struct.pack("<qQ", tag, val) for tag, val in dyn_entries)

    shstrtab_off = _align8(dyn_off + len(dyn_bytes))
    shoff = _align8(shstrtab_off + len(shstrtab))
    total_size = shoff + 64 * 4

    buf = bytearray(total_size)

    e_ident = b"\x7fELF" + bytes([2, 1, 1, 0]) + b"\x00" * 8
    ehdr = e_ident + struct.pack(
        "<HHIQQQIHHHHHH",
        sdk.ET_DYN,
        e_machine,
        1,          # e_version
        0,          # e_entry
        ehdr_size,  # e_phoff
        shoff,      # e_shoff
        0,          # e_flags
        64,         # e_ehsize
        56,         # e_phentsize
        2,          # e_phnum
        64,         # e_shentsize
        4,          # e_shnum
        3,          # e_shstrndx
    )
    buf[0:64] = ehdr

    ph_load = struct.pack("<IIQQQQQQ", 1, 5, 0, 0, 0, total_size, total_size, 0x1000)
    ph_dyn = struct.pack("<IIQQQQQQ", 2, 6, dyn_off, dyn_off, dyn_off, len(dyn_bytes), len(dyn_bytes), 8)
    buf[64 : 64 + 112] = ph_load + ph_dyn

    buf[dynstr_off : dynstr_off + len(dynstr)] = dynstr
    buf[dyn_off : dyn_off + len(dyn_bytes)] = dyn_bytes
    buf[shstrtab_off : shstrtab_off + len(shstrtab)] = shstrtab

    sh0 = struct.pack("<IIQQQQIIQQ", 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
    sh1 = struct.pack("<IIQQQQIIQQ", shname_dynstr, 3, 2, dynstr_off, dynstr_off, len(dynstr), 0, 0, 1, 0)
    sh2 = struct.pack("<IIQQQQIIQQ", shname_dynamic, sdk.SHT_DYNAMIC, 3, dyn_off, dyn_off, len(dyn_bytes), 1, 0, 8, 16)
    sh3 = struct.pack("<IIQQQQIIQQ", shname_shstrtab, 3, 0, 0, shstrtab_off, len(shstrtab), 0, 0, 1, 0)
    buf[shoff : shoff + 256] = sh0 + sh1 + sh2 + sh3
    return bytes(buf)


def build_synthetic_source_bundle(
    source_dir: Path,
    *,
    openssl_version: str = "3.6.5",
    generation: str = "aunix-gen-2411-42",
    dev_generation: str | None = None,
    lib_generation: str | None = None,
    dev_drv: str = "openssl-3.6.5-dev-drv01",
    lib_drv: str = "openssl-3.6.5-dev-drv01",
    ssl_machine: int = sdk.EM_X86_64,
    ssl_soname: str = "libssl.so.3",
    include_configuration_h: bool = True,
) -> Path:
    """Create an offline Aunix OpenSSL source bundle with `source.json`."""
    if source_dir.exists():
        shutil.rmtree(source_dir)
    (source_dir / "include" / "openssl").mkdir(parents=True, exist_ok=True)
    (source_dir / "lib").mkdir(parents=True, exist_ok=True)

    header_contents = {
        "include/openssl/ssl.h": b"#ifndef OPENSSL_SSL_H\n#define OPENSSL_SSL_H\nconst void *TLS_method(void);\n#endif\n",
        "include/openssl/opensslv.h": f'#ifndef OPENSSL_OPENSSLV_H\n# define OPENSSL_VERSION_STR "{openssl_version}"\n#endif\n'.encode("utf-8"),
        "include/openssl/evp.h": b"#ifndef OPENSSL_EVP_H\n#define OPENSSL_EVP_H\n#endif\n",
    }
    if include_configuration_h:
        header_contents["include/openssl/configuration.h"] = b"#define SIXTY_FOUR_BIT_LONG\n"

    files_table: list[dict] = []
    for rel, data in sorted(header_contents.items()):
        p = source_dir / rel
        p.write_bytes(data)
        files_table.append(
            {
                "path": rel,
                "source": "dev",
                "size": len(data),
                "sha256": sdk.sha256_bytes(data),
            }
        )

    lib_contents = {
        "lib/libcrypto.so.3": _make_elf64_shared_lib(
            e_machine=sdk.EM_X86_64,
            soname="libcrypto.so.3",
            needed=("libc.so.6",),
        ),
        "lib/libssl.so.3": _make_elf64_shared_lib(
            e_machine=ssl_machine,
            soname=ssl_soname,
            needed=("libcrypto.so.3", "libc.so.6"),
        ),
    }
    for rel, data in sorted(lib_contents.items()):
        p = source_dir / rel
        p.write_bytes(data)
        files_table.append(
            {
                "path": rel,
                "source": "lib",
                "size": len(data),
                "sha256": sdk.sha256_bytes(data),
            }
        )

    files_table.sort(key=lambda row: row["path"])
    source_doc = {
        "schema_version": 1,
        "target": sdk.DEFAULT_TARGET,
        "abi": sdk.DEFAULT_ABI,
        "system_generation": generation,
        "nix_lock_sha256": "a" * 64,
        "openssl_version": openssl_version,
        "dev_output": {
            "store_path": f"/nix/store/0000-openssl-{openssl_version}-dev",
            "derivation_id": dev_drv,
            "system_generation": dev_generation or generation,
        },
        "lib_output": {
            "store_path": f"/nix/store/0000-openssl-{openssl_version}",
            "derivation_id": lib_drv,
            "system_generation": lib_generation or generation,
        },
        "files": files_table,
    }
    (source_dir / "source.json").write_text(json.dumps(source_doc, indent=2) + "\n", encoding="utf-8")
    return source_dir


class TestAunixSdk(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="aunix_sdk_test_")
        self.root = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def test_01_v01_import_matching_generation_and_readelf_valid(self) -> None:
        src = build_synthetic_source_bundle(self.root / "src")
        out = self.root / "sdk"
        res = sdk.import_sdk(src, out, expected_generation="aunix-gen-2411-42")
        self.assertEqual(res["system_generation"], "aunix-gen-2411-42")
        manifest = json.loads((out / "sysroot-manifest.json").read_text(encoding="utf-8"))
        paths = [row["path"] for row in manifest["files"]]
        self.assertEqual(paths, sorted(paths))
        self.assertEqual((out / "lib" / "libssl.so").read_bytes(), (out / "lib" / "libssl.so.3").read_bytes())

        readelf_bin = shutil.which("readelf")
        if readelf_bin:
            proc = subprocess.run(
                [readelf_bin, "-hW", "-dW", str(out / "lib" / "libssl.so.3")],
                env={**os.environ, "LC_ALL": "C"},
                capture_output=True,
                text=True,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertIn("Advanced Micro Devices X86-64", proc.stdout)
            self.assertIn("Library soname: [libssl.so.3]", proc.stdout)

    def test_02_v01_reject_mismatched_dev_lib_generation_same_version(self) -> None:
        src = build_synthetic_source_bundle(
            self.root / "src_gen_mismatch",
            openssl_version="3.6.5",
            generation="aunix-gen-2411-42",
            dev_generation="aunix-gen-2411-41",
            lib_generation="aunix-gen-2411-42",
        )
        with self.assertRaises(sdk.SdkError) as ctx:
            sdk.import_sdk(src, self.root / "sdk_bad_gen")
        self.assertEqual(ctx.exception.stage, "provenance")

        src_drv = build_synthetic_source_bundle(
            self.root / "src_drv_mismatch",
            openssl_version="3.6.5",
            dev_drv="openssl-3.6.5-dev-drvA",
            lib_drv="openssl-3.6.5-dev-drvB",
        )
        with self.assertRaises(sdk.SdkError) as ctx2:
            sdk.import_sdk(src_drv, self.root / "sdk_bad_drv")
        self.assertEqual(ctx2.exception.stage, "provenance")

    def test_03_v02_relocated_verify_offline_after_source_deleted(self) -> None:
        src = build_synthetic_source_bundle(self.root / "src_reloc")
        out1 = self.root / "sdk_a"
        res = sdk.import_sdk(src, out1)
        digest = res["manifest_sha256"]

        out2 = self.root / "relocated" / "sdk_b"
        shutil.copytree(out1, out2)
        shutil.rmtree(src)
        shutil.rmtree(out1)

        ver = sdk.verify_sysroot(out2, digest)
        self.assertTrue(ver["verified"])
        self.assertEqual(ver["manifest_sha256"], digest)

    def test_04_v02_ensure_openssl_sysroot_offline_never_calls_ssh(self) -> None:
        missing = self.root / "missing_sysroot"
        with mock.patch("subprocess.check_output") as m_co, mock.patch("subprocess.run") as m_run:
            with self.assertRaises(RuntimeError) as ctx:
                prep.ensure_openssl_sysroot(missing, "visus@192.168.29.131", sdk_sha256=None, offline=True)
            self.assertIn("aunix_sdk.py import", str(ctx.exception))
            m_co.assert_not_called()
            m_run.assert_not_called()

            with self.assertRaises(sdk.SdkError) as ctx2:
                prep.ensure_openssl_sysroot(missing, "visus@192.168.29.131", sdk_sha256="b" * 64, offline=True)
            self.assertEqual(ctx2.exception.stage, "sysroot")
            m_co.assert_not_called()
            m_run.assert_not_called()

    def test_05_v03_reject_tampered_non_ssl_header(self) -> None:
        src = build_synthetic_source_bundle(self.root / "src_evp")
        out = self.root / "sdk_evp"
        res = sdk.import_sdk(src, out)

        evp_h = out / "include" / "openssl" / "evp.h"
        evp_h.write_text("#define TAMPERED_EVP 1\n", encoding="utf-8")
        with self.assertRaises(sdk.SdkError) as ctx:
            sdk.verify_sysroot(out, res["manifest_sha256"])
        self.assertEqual(ctx.exception.stage, "file_digest")
        self.assertIn("include/openssl/evp.h", str(ctx.exception))

    def test_06_v03_reject_tampered_unversioned_so(self) -> None:
        src = build_synthetic_source_bundle(self.root / "src_so")
        out = self.root / "sdk_so"
        res = sdk.import_sdk(src, out)

        so_alias = out / "lib" / "libssl.so"
        so_alias.write_bytes(b"corrupted-unversioned-so")
        with self.assertRaises(sdk.SdkError) as ctx:
            sdk.verify_sysroot(out, res["manifest_sha256"])
        self.assertIn("lib/libssl.so", str(ctx.exception))

    def test_07_v03_reject_joint_file_and_manifest_rewrite(self) -> None:
        src = build_synthetic_source_bundle(self.root / "src_rewrite")
        out = self.root / "sdk_rewrite"
        res = sdk.import_sdk(src, out)
        trusted_sha = res["manifest_sha256"]

        # Rewrite both libssl.so.3 and sysroot-manifest.json digest table
        new_lib = _make_elf64_shared_lib(e_machine=sdk.EM_X86_64, soname="libssl.so.3", needed=("libc.so.6", "libevil.so.1"))
        for p in (out / "lib" / "libssl.so.3", out / "lib" / "libssl.so"):
            p.write_bytes(new_lib)
        manifest_path = out / "sysroot-manifest.json"
        doc = json.loads(manifest_path.read_text(encoding="utf-8"))
        for row in doc["files"]:
            if row["path"] in ("lib/libssl.so.3", "lib/libssl.so"):
                row["size"] = len(new_lib)
                row["sha256"] = sdk.sha256_bytes(new_lib)
        manifest_path.write_text(json.dumps(doc, indent=2) + "\n", encoding="utf-8")

        with self.assertRaises(sdk.SdkError) as ctx:
            sdk.verify_sysroot(out, trusted_sha)
        self.assertEqual(ctx.exception.stage, "manifest_digest")

    def test_08_v03_reject_wrong_arch_aarch64_elf(self) -> None:
        src_arm = build_synthetic_source_bundle(self.root / "src_arm", ssl_machine=sdk.EM_AARCH64)
        with self.assertRaises(sdk.SdkError) as ctx:
            sdk.import_sdk(src_arm, self.root / "sdk_arm")
        self.assertEqual(ctx.exception.stage, "elf")
        self.assertIn("AArch64", ctx.exception.detail)

    def test_09_v03_reject_wrong_soname(self) -> None:
        src_bad_soname = build_synthetic_source_bundle(self.root / "src_bad_soname", ssl_soname="libwrong.so.9")
        with self.assertRaises(sdk.SdkError) as ctx:
            sdk.import_sdk(src_bad_soname, self.root / "sdk_bad_soname")
        self.assertEqual(ctx.exception.stage, "elf")
        self.assertIn("libwrong.so.9", ctx.exception.detail)

    def test_10_v04_reject_missing_generated_header_preserves_old_good_dir(self) -> None:
        good_src = build_synthetic_source_bundle(self.root / "good_src")
        out = self.root / "sdk_keep"
        good_res = sdk.import_sdk(good_src, out)
        orig_manifest_bytes = (out / "sysroot-manifest.json").read_bytes()

        bad_src = build_synthetic_source_bundle(self.root / "bad_src", include_configuration_h=False)
        with self.assertRaises(sdk.SdkError) as ctx:
            sdk.import_sdk(bad_src, out)
        self.assertEqual(ctx.exception.stage, "headers")
        self.assertEqual((out / "sysroot-manifest.json").read_bytes(), orig_manifest_bytes)
        self.assertTrue(sdk.verify_sysroot(out, good_res["manifest_sha256"])["verified"])

    def test_11_v04_reject_traversal_symlink_and_case_collision_preserving_good_dir(self) -> None:
        good_src = build_synthetic_source_bundle(self.root / "good_src2")
        out = self.root / "sdk_keep2"
        good_res = sdk.import_sdk(good_src, out)

        # Case collision
        col_src = build_synthetic_source_bundle(self.root / "col_src")
        extra_hdr = col_src / "include" / "openssl" / "SSL.h"
        extra_data = b"// upper\n"
        extra_hdr.write_bytes(extra_data)
        sdoc = json.loads((col_src / "source.json").read_text(encoding="utf-8"))
        sdoc["files"].append({"path": "include/openssl/SSL.h", "source": "dev", "size": len(extra_data), "sha256": sdk.sha256_bytes(extra_data)})
        (col_src / "source.json").write_text(json.dumps(sdoc, indent=2), encoding="utf-8")
        with self.assertRaises(sdk.SdkError) as ctx_col:
            sdk.import_sdk(col_src, out)
        self.assertEqual(ctx_col.exception.stage, "path")

        # Traversal
        trav_src = build_synthetic_source_bundle(self.root / "trav_src")
        tdoc = json.loads((trav_src / "source.json").read_text(encoding="utf-8"))
        tdoc["files"][0]["path"] = "../escape.h"
        (trav_src / "source.json").write_text(json.dumps(tdoc, indent=2), encoding="utf-8")
        with self.assertRaises(sdk.SdkError) as ctx_trav:
            sdk.import_sdk(trav_src, out)
        self.assertEqual(ctx_trav.exception.stage, "path")

        # Symlink inside temp source dir (never inside worktrees)
        sym_src = build_synthetic_source_bundle(self.root / "sym_src")
        sym_target = sym_src / "include" / "openssl" / "ssl.h"
        (sym_src / "include" / "openssl" / "link.h").symlink_to(sym_target)
        with self.assertRaises(sdk.SdkError) as ctx_sym:
            sdk.import_sdk(sym_src, out)
        self.assertEqual(ctx_sym.exception.stage, "source")

        self.assertTrue(sdk.verify_sysroot(out, good_res["manifest_sha256"])["verified"])

    def test_12_v04_reject_legacy_plan153_metadata(self) -> None:
        legacy = self.root / "legacy_plan153"
        (legacy / "include" / "openssl").mkdir(parents=True)
        (legacy / "lib").mkdir(parents=True)
        (legacy / "include" / "openssl" / "ssl.h").write_text("// old\n", encoding="utf-8")
        (legacy / "lib" / "libssl.so.3").write_bytes(b"old")
        (legacy / "lib" / "libssl.so").write_bytes(b"old")
        (legacy / "lib" / "libcrypto.so.3").write_bytes(b"old")
        (legacy / "lib" / "libcrypto.so").write_bytes(b"old")
        old_meta = {
            "host": "visus@192.168.29.131",
            "remote_include": "/nix/store/old-dev/include",
            "libssl_sha256": "0" * 64,
        }
        (legacy / "sysroot-manifest.json").write_text(json.dumps(old_meta), encoding="utf-8")
        digest = sdk.sha256_file(legacy / "sysroot-manifest.json")

        with self.assertRaises(sdk.SdkError) as ctx:
            prep.ensure_openssl_sysroot(legacy, "visus@192.168.29.131", sdk_sha256=digest, offline=True)
        self.assertEqual(ctx.exception.stage, "legacy_metadata")

    def test_13_target_env_returns_scoped_openssl_vars_and_isolates_os_environ(self) -> None:
        src = build_synthetic_source_bundle(self.root / "src_env")
        out = self.root / "sdk_env"
        res = sdk.import_sdk(src, out)

        os_before = dict(os.environ)
        env_bundle = sdk.target_env(out, res["manifest_sha256"])
        self.assertEqual(dict(os.environ), os_before)
        delta = env_bundle["env"]
        self.assertEqual(delta["OPENSSL_NO_VENDOR"], "1")
        self.assertEqual(delta["X86_64_UNKNOWN_LINUX_GNU_OPENSSL_INCLUDE_DIR"], str(out.resolve() / "include"))
        self.assertEqual(delta["X86_64_UNKNOWN_LINUX_GNU_OPENSSL_LIB_DIR"], str(out.resolve() / "lib"))
        self.assertNotIn("PKG_CONFIG_PATH", delta)

    def test_14_probe_rejects_host_usr_include_and_prepare_help_works(self) -> None:
        src = build_synthetic_source_bundle(self.root / "src_prb")
        out = self.root / "sdk_prb"
        res = sdk.import_sdk(src, out)

        with self.assertRaises(sdk.SdkError) as ctx:
            sdk.probe_sdk_link(
                out,
                res["manifest_sha256"],
                self.root / "tc.json",
                self.root / "zig",
                self.root / "probe_out",
                extra_include_dirs=["/usr/include"],
            )
        self.assertEqual(ctx.exception.stage, "host_contamination")

        proc = subprocess.run(
            [sys.executable, "-B", str(SCRIPTS_DIR / "prepare_autoui_linux.py"), "--help"],
            capture_output=True,
            text=True,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("--sdk-sha256", proc.stdout)
        self.assertIn("--offline-sdk", proc.stdout)
        self.assertIn("--sysroot", proc.stdout)


if __name__ == "__main__":
    unittest.main()
