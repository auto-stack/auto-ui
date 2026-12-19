#!/usr/bin/env python3
"""M3.5 X2: Offline Aunix target SDK importer, verifier, and link probe.

Manages versioned x86_64 OpenSSL target headers and libraries imported from an
explicit Aunix source bundle (`source.json`) into a self-contained sysroot with
`sysroot-manifest.json` verified against an independent manifest SHA-256.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import struct
import subprocess
import sys
import uuid

SCHEMA_VERSION = 1
DEFAULT_TARGET = "x86_64-unknown-linux-gnu"
DEFAULT_ABI = "x86_64-unknown-linux-gnu.2.42"

EM_X86_64 = 0x3E
EM_AARCH64 = 0xB7
ET_DYN = 3
SHT_DYNAMIC = 6
DT_NULL = 0
DT_NEEDED = 1
DT_SONAME = 14

ELF_MACHINE_NAMES = {
    EM_X86_64: "x86_64",
    EM_AARCH64: "AArch64",
}

REQUIRED_HEADERS = (
    "include/openssl/ssl.h",
    "include/openssl/opensslv.h",
    "include/openssl/configuration.h",
)

REQUIRED_SHARED_LIBS = (
    ("lib/libssl.so.3", "lib/libssl.so", "libssl.so.3"),
    ("lib/libcrypto.so.3", "lib/libcrypto.so", "libcrypto.so.3"),
)

MANIFEST_FILENAME = "sysroot-manifest.json"
SOURCE_FILENAME = "source.json"


class SdkError(RuntimeError):
    """Structured fail-closed error raised during SDK import/verify/probe."""

    def __init__(self, stage: str, path: str | Path | None, detail: str) -> None:
        self.stage = stage
        self.path = str(path) if path is not None else ""
        self.detail = detail
        prefix = f"[{stage}]" + (f" ({self.path})" if self.path else "")
        super().__init__(f"{prefix} {detail}")


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def _is_hex64(value: object) -> bool:
    return isinstance(value, str) and len(value) == 64 and all(c in "0123456789abcdef" for c in value)


def _validate_relpath(rel: object, *, stage: str) -> str:
    if not isinstance(rel, str) or not rel:
        raise SdkError(stage, str(rel), "Empty or non-string relative path")
    if rel.startswith("/") or "\\" in rel or "\x00" in rel:
        raise SdkError(stage, rel, f"Invalid relative path syntax: {rel!r}")
    if any(ord(ch) < 32 for ch in rel):
        raise SdkError(stage, rel, f"Control character in relative path: {rel!r}")
    parts = rel.split("/")
    if any(part in ("", ".", "..") for part in parts):
        raise SdkError(stage, rel, f"Unsafe path traversal or empty segment in: {rel!r}")
    normalized = str(PurePosixPath(rel))
    if normalized != rel:
        raise SdkError(stage, rel, f"Non-canonical relative path {rel!r} (expected {normalized!r})")
    return rel


def _walk_real_files_no_symlinks(root: Path, *, ignore_names: set[str], stage: str) -> dict[str, Path]:
    """Walk directory tree rejecting any symlink and checking case collisions."""
    if root.is_symlink():
        raise SdkError(stage, root, "Root directory itself cannot be a symlink")
    if not root.is_dir():
        raise SdkError(stage, root, "Directory does not exist")

    found: dict[str, Path] = {}
    lower_seen: dict[str, str] = {}

    def _recurse(cur_dir: Path, prefix: str) -> None:
        for entry in sorted(cur_dir.iterdir(), key=lambda p: p.name):
            if entry.is_symlink():
                rel = f"{prefix}/{entry.name}" if prefix else entry.name
                raise SdkError(stage, rel, f"Symlinks are forbidden inside SDK trees: {rel}")
            rel = f"{prefix}/{entry.name}" if prefix else entry.name
            if not prefix and entry.name in ignore_names:
                continue
            low = rel.lower()
            if low in lower_seen and lower_seen[low] != rel:
                raise SdkError(
                    stage,
                    rel,
                    f"Case-folding collision between {lower_seen[low]!r} and {rel!r}",
                )
            lower_seen[low] = rel
            if entry.is_dir():
                _recurse(entry, rel)
            elif entry.is_file():
                found[rel] = entry
            else:
                raise SdkError(stage, rel, f"Unsupported non-regular filesystem entry: {rel}")

    _recurse(root, "")
    return found


def _read_cstr(buf: bytes, offset: int) -> str:
    if offset < 0 or offset >= len(buf):
        return ""
    end = buf.find(b"\x00", offset)
    if end == -1:
        end = len(buf)
    return buf[offset:end].decode("utf-8", errors="replace")


def inspect_shared_lib_elf(
    path: Path,
    *,
    expected_machine: int = EM_X86_64,
    expected_soname: str | None = None,
) -> dict:
    """Inspect ELF64 little-endian shared library and verify architecture & DT_SONAME."""
    if path.is_symlink() or not path.is_file():
        raise SdkError("elf", path, "Shared library missing or is a symlink")
    data = path.read_bytes()
    if len(data) < 64 or data[:4] != b"\x7fELF":
        raise SdkError("elf", path, "Not an ELF binary")
    ei_class, ei_data = data[4], data[5]
    if ei_class != 2 or ei_data != 1:
        raise SdkError("elf", path, f"Expected ELF64 little-endian, got class={ei_class} data={ei_data}")

    e_type, e_machine = struct.unpack_from("<HH", data, 16)
    arch = ELF_MACHINE_NAMES.get(e_machine, f"unknown(0x{e_machine:x})")
    if e_type != ET_DYN:
        raise SdkError("elf", path, f"Expected ET_DYN shared object (3), got e_type={e_type}")
    if e_machine != expected_machine:
        exp_name = ELF_MACHINE_NAMES.get(expected_machine, f"0x{expected_machine:x}")
        raise SdkError("elf", path, f"Wrong ELF architecture: expected {exp_name}, got {arch} (0x{e_machine:x})")

    e_shoff = struct.unpack_from("<Q", data, 40)[0]
    e_shentsize, e_shnum = struct.unpack_from("<HH", data, 58)
    soname: str | None = None
    needed: list[str] = []

    if e_shoff and e_shnum and e_shentsize >= 64:
        shdrs = []
        for idx in range(e_shnum):
            off = e_shoff + idx * e_shentsize
            if off + 64 > len(data):
                raise SdkError("elf", path, f"Truncated ELF section header {idx}")
            sh = struct.unpack_from("<IIQQQQIIQQ", data, off)
            shdrs.append(
                {
                    "sh_type": sh[1],
                    "sh_offset": sh[4],
                    "sh_size": sh[5],
                    "sh_link": sh[6],
                }
            )
        for sh in shdrs:
            if sh["sh_type"] == SHT_DYNAMIC:
                link_idx = sh["sh_link"]
                if link_idx >= len(shdrs):
                    raise SdkError("elf", path, "Invalid sh_link on .dynamic section")
                str_sh = shdrs[link_idx]
                dynstr = data[str_sh["sh_offset"] : str_sh["sh_offset"] + str_sh["sh_size"]]
                dyn_off = sh["sh_offset"]
                dyn_end = dyn_off + sh["sh_size"]
                if dyn_end > len(data):
                    raise SdkError("elf", path, "Truncated .dynamic section")
                for pos in range(dyn_off, dyn_end - 15, 16):
                    d_tag, d_val = struct.unpack_from("<qQ", data, pos)
                    if d_tag == DT_NULL:
                        break
                    if d_tag == DT_SONAME:
                        soname = _read_cstr(dynstr, d_val)
                    elif d_tag == DT_NEEDED:
                        needed.append(_read_cstr(dynstr, d_val))

    if expected_soname is not None and soname != expected_soname:
        raise SdkError(
            "elf",
            path,
            f"Unexpected DT_SONAME {soname!r}; expected {expected_soname!r}",
        )
    for dep in needed:
        if "aarch64" in dep or dep.startswith("/usr/") or dep.startswith("/lib/aarch64"):
            raise SdkError("elf", path, f"Contaminated DT_NEEDED entry {dep!r}")

    return {
        "arch": arch,
        "e_machine": e_machine,
        "e_type": e_type,
        "soname": soname,
        "needed": needed,
    }


def _check_opensslv_version(header_path: Path, expected_version: str) -> None:
    text = header_path.read_text(encoding="utf-8", errors="replace")
    m = re.search(r'#\s*define\s+OPENSSL_VERSION_STR\s+"([^"]+)"', text)
    if not m:
        raise SdkError(
            "headers",
            header_path,
            "Missing OPENSSL_VERSION_STR macro in include/openssl/opensslv.h",
        )
    actual = m.group(1).strip()
    if actual != expected_version:
        raise SdkError(
            "headers",
            header_path,
            f"OpenSSL header version {actual!r} disagrees with declared version {expected_version!r}",
        )


def _validate_source_tree(source_dir: Path, *, expected_generation: str | None = None) -> tuple[dict, dict[str, Path]]:
    if source_dir.is_symlink() or not source_dir.is_dir():
        raise SdkError("source", source_dir, f"Invalid SDK source directory: {source_dir}")
    src_json_path = source_dir / SOURCE_FILENAME
    if src_json_path.is_symlink() or not src_json_path.is_file():
        raise SdkError("source", src_json_path, f"Missing {SOURCE_FILENAME} in {source_dir}")
    try:
        src_doc = json.loads(src_json_path.read_text(encoding="utf-8"))
    except Exception as exc:
        raise SdkError("source", src_json_path, f"Malformed {SOURCE_FILENAME}: {exc}") from exc
    if not isinstance(src_doc, dict) or src_doc.get("schema_version") != SCHEMA_VERSION:
        raise SdkError("source", src_json_path, f"Unsupported source schema_version in {src_json_path}")

    if src_doc.get("target") != DEFAULT_TARGET or src_doc.get("abi") != DEFAULT_ABI:
        raise SdkError(
            "target",
            src_json_path,
            f"Unexpected target/abi in source.json: target={src_doc.get('target')!r} abi={src_doc.get('abi')!r}",
        )

    sys_gen = src_doc.get("system_generation")
    nix_lock = src_doc.get("nix_lock_sha256")
    openssl_ver = src_doc.get("openssl_version")
    if not isinstance(sys_gen, str) or not sys_gen.strip():
        raise SdkError("provenance", src_json_path, "Missing system_generation in source.json")
    if not _is_hex64(nix_lock):
        raise SdkError("provenance", src_json_path, "Invalid nix_lock_sha256 in source.json")
    if not isinstance(openssl_ver, str) or not openssl_ver.strip():
        raise SdkError("provenance", src_json_path, "Missing openssl_version in source.json")
    if expected_generation is not None and sys_gen != expected_generation:
        raise SdkError(
            "generation",
            src_json_path,
            f"System generation mismatch: expected {expected_generation!r}, got {sys_gen!r}",
        )

    dev_out = src_doc.get("dev_output")
    lib_out = src_doc.get("lib_output")
    if not isinstance(dev_out, dict) or not isinstance(lib_out, dict):
        raise SdkError("provenance", src_json_path, "Missing dev_output/lib_output lineage records")
    for label, out_rec in (("dev_output", dev_out), ("lib_output", lib_out)):
        for k in ("store_path", "derivation_id", "system_generation"):
            if not isinstance(out_rec.get(k), str) or not out_rec[k].strip():
                raise SdkError("provenance", src_json_path, f"Missing {label}.{k} in source.json")
    if dev_out["system_generation"] != sys_gen or lib_out["system_generation"] != sys_gen:
        raise SdkError(
            "provenance",
            src_json_path,
            f"dev/lib system_generation mismatch: top={sys_gen!r}, dev={dev_out['system_generation']!r}, lib={lib_out['system_generation']!r}",
        )
    if dev_out["derivation_id"] != lib_out["derivation_id"]:
        raise SdkError(
            "provenance",
            src_json_path,
            f"dev_output and lib_output come from different derivations: "
            f"{dev_out['derivation_id']!r} vs {lib_out['derivation_id']!r}",
        )

    files_spec = src_doc.get("files")
    if not isinstance(files_spec, list) or not files_spec:
        raise SdkError("source", src_json_path, "source.json files table must be a non-empty list")

    declared: dict[str, dict] = {}
    lower_declared: dict[str, str] = {}
    for entry in files_spec:
        if not isinstance(entry, dict):
            raise SdkError("source", src_json_path, "Invalid file entry in source.json")
        rel = _validate_relpath(entry.get("path"), stage="path")
        if not (rel.startswith("include/openssl/") or rel in ("lib/libssl.so.3", "lib/libcrypto.so.3")):
            raise SdkError("path", rel, f"Path outside allowed OpenSSL SDK boundaries: {rel!r}")
        if rel in declared:
            raise SdkError("path", rel, f"Duplicate declared file path: {rel!r}")
        low = rel.lower()
        if low in lower_declared:
            raise SdkError("path", rel, f"Case-folding duplicate in source.json: {lower_declared[low]!r} vs {rel!r}")
        lower_declared[low] = rel
        if entry.get("source") not in ("dev", "lib"):
            raise SdkError("provenance", rel, f"Invalid file source tag {entry.get('source')!r} for {rel!r}")
        if not isinstance(entry.get("size"), int) or entry["size"] < 0 or not _is_hex64(entry.get("sha256")):
            raise SdkError("source", rel, f"Invalid size/sha256 metadata for {rel!r}")
        declared[rel] = entry

    for req_hdr in REQUIRED_HEADERS:
        if req_hdr not in declared:
            raise SdkError("headers", req_hdr, f"Missing required OpenSSL header in source.json: {req_hdr}")
    for versioned_lib, _, _ in REQUIRED_SHARED_LIBS:
        if versioned_lib not in declared:
            raise SdkError("libs", versioned_lib, f"Missing required shared library in source.json: {versioned_lib}")

    disk_files = _walk_real_files_no_symlinks(source_dir, ignore_names={SOURCE_FILENAME}, stage="source")
    if set(disk_files.keys()) != set(declared.keys()):
        missing = sorted(set(declared.keys()) - set(disk_files.keys()))
        extra = sorted(set(disk_files.keys()) - set(declared.keys()))
        raise SdkError("file_set", source_dir, f"Source tree file mismatch: missing={missing}, extra={extra}")

    for rel, path in sorted(disk_files.items()):
        exp = declared[rel]
        actual_size = path.stat().st_size
        actual_sha = sha256_file(path)
        if actual_size != exp["size"] or actual_sha != exp["sha256"]:
            raise SdkError(
                "file_digest",
                rel,
                f"Source file content mismatch for {rel}: expected size={exp['size']} sha={exp['sha256']}, "
                f"got size={actual_size} sha={actual_sha}",
            )

    _check_opensslv_version(disk_files["include/openssl/opensslv.h"], openssl_ver)
    return src_doc, disk_files


def import_sdk(
    source_dir: Path | str,
    out_dir: Path | str,
    *,
    expected_generation: str | None = None,
) -> dict:
    """Validate approved Aunix source bundle and atomically materialize an offline sysroot."""
    src_root = Path(source_dir).resolve()
    dst_root = Path(out_dir).resolve()
    if dst_root.is_symlink():
        raise SdkError("out", dst_root, "Destination sysroot path cannot be a symlink")

    src_doc, disk_files = _validate_source_tree(src_root, expected_generation=expected_generation)

    dst_root.parent.mkdir(parents=True, exist_ok=True)
    token = f"{os.getpid()}.{uuid.uuid4().hex[:8]}"
    staging = dst_root.parent / f".{dst_root.name}.staging.{token}"
    backup = dst_root.parent / f".{dst_root.name}.backup.{token}"

    try:
        staging.mkdir(parents=True, exist_ok=False)
        manifest_files: dict[str, dict] = {}
        for rel, src_file in sorted(disk_files.items()):
            dst_file = staging / rel
            dst_file.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(src_file, dst_file)
            src_entry = next(item for item in src_doc["files"] if item["path"] == rel)
            manifest_files[rel] = {
                "path": rel,
                "source": src_entry["source"],
                "size": dst_file.stat().st_size,
                "sha256": sha256_file(dst_file),
            }

        libraries_meta: dict[str, dict] = {}
        for versioned_lib, alias_lib, expected_soname in REQUIRED_SHARED_LIBS:
            ver_path = staging / versioned_lib
            elf_info = inspect_shared_lib_elf(ver_path, expected_machine=EM_X86_64, expected_soname=expected_soname)
            libraries_meta[versioned_lib] = elf_info

            alias_path = staging / alias_lib
            shutil.copyfile(ver_path, alias_path)
            manifest_files[alias_lib] = {
                "path": alias_lib,
                "source": "derived",
                "size": alias_path.stat().st_size,
                "sha256": sha256_file(alias_path),
            }

        manifest = {
            "schema_version": SCHEMA_VERSION,
            "target": DEFAULT_TARGET,
            "abi": DEFAULT_ABI,
            "system_generation": src_doc["system_generation"],
            "nix_lock_sha256": src_doc["nix_lock_sha256"],
            "openssl_version": src_doc["openssl_version"],
            "source_metadata": {
                "dev_output": src_doc["dev_output"],
                "lib_output": src_doc["lib_output"],
            },
            "libraries": libraries_meta,
            "files": [manifest_files[k] for k in sorted(manifest_files.keys())],
        }
        manifest_path = staging / MANIFEST_FILENAME
        manifest_bytes = (json.dumps(manifest, indent=2, sort_keys=False) + "\n").encode("utf-8")
        manifest_path.write_bytes(manifest_bytes)
        manifest_sha = sha256_bytes(manifest_bytes)

        verify_sysroot(staging, manifest_sha, expected_generation=expected_generation)

        had_existing = dst_root.exists()
        if had_existing:
            shutil.move(str(dst_root), str(backup))
        try:
            shutil.move(str(staging), str(dst_root))
        except Exception:
            if had_existing and backup.exists() and not dst_root.exists():
                shutil.move(str(backup), str(dst_root))
            raise
        if had_existing and backup.exists():
            shutil.rmtree(backup)

        return {
            "sysroot": str(dst_root),
            "manifest_path": str(dst_root / MANIFEST_FILENAME),
            "manifest_sha256": manifest_sha,
            "files_count": len(manifest["files"]),
            "system_generation": manifest["system_generation"],
            "openssl_version": manifest["openssl_version"],
        }
    finally:
        if staging.exists():
            shutil.rmtree(staging, ignore_errors=True)


def verify_sysroot(
    sysroot_dir: Path | str,
    sdk_sha256: str,
    *,
    target: str = DEFAULT_TARGET,
    expected_generation: str | None = None,
) -> dict:
    """Strictly verify an imported offline sysroot against an independent manifest SHA-256."""
    if not _is_hex64(sdk_sha256):
        raise SdkError("manifest_digest", str(sysroot_dir), f"Invalid sdk_sha256 hex digest: {sdk_sha256!r}")
    root = Path(sysroot_dir)
    if root.is_symlink() or not root.is_dir():
        raise SdkError("sysroot", root, f"Sysroot directory missing or symlinked: {root}")

    manifest_path = root / MANIFEST_FILENAME
    if manifest_path.is_symlink() or not manifest_path.is_file():
        raise SdkError(
            "manifest",
            manifest_path,
            f"Missing {MANIFEST_FILENAME}. Rebuild using `scripts/aunix_sdk.py import --source <DIR> --out {root}`.",
        )

    actual_manifest_sha = sha256_file(manifest_path)
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except Exception as exc:
        raise SdkError("manifest", manifest_path, f"Malformed JSON in {MANIFEST_FILENAME}: {exc}") from exc
    if not isinstance(manifest, dict):
        raise SdkError("manifest", manifest_path, f"{MANIFEST_FILENAME} must contain a JSON object")

    if "schema_version" not in manifest:
        raise SdkError(
            "legacy_metadata",
            manifest_path,
            "Detected legacy plan-153 sysroot metadata lacking schema_version=1; rebuild with `scripts/aunix_sdk.py import`.",
        )
    if manifest.get("schema_version") != SCHEMA_VERSION:
        raise SdkError(
            "manifest",
            manifest_path,
            f"Unsupported schema_version {manifest.get('schema_version')!r}; expected {SCHEMA_VERSION}",
        )

    if actual_manifest_sha != sdk_sha256:
        raise SdkError(
            "manifest_digest",
            manifest_path,
            f"{MANIFEST_FILENAME} SHA-256 mismatch: expected {sdk_sha256}, got {actual_manifest_sha}",
        )

    if manifest.get("target") != target or manifest.get("abi") != DEFAULT_ABI:
        raise SdkError(
            "target",
            manifest_path,
            f"Sysroot target/abi mismatch: got target={manifest.get('target')!r} abi={manifest.get('abi')!r}",
        )
    if expected_generation is not None and manifest.get("system_generation") != expected_generation:
        raise SdkError(
            "generation",
            manifest_path,
            f"Sysroot generation mismatch: expected {expected_generation!r}, got {manifest.get('system_generation')!r}",
        )

    files_list = manifest.get("files")
    if not isinstance(files_list, list) or not files_list:
        raise SdkError("manifest", manifest_path, "Manifest files list is empty")

    declared_paths: list[str] = []
    declared_map: dict[str, dict] = {}
    for entry in files_list:
        if not isinstance(entry, dict):
            raise SdkError("manifest", manifest_path, "Invalid entry in manifest files list")
        rel = _validate_relpath(entry.get("path"), stage="path")
        if rel in declared_map:
            raise SdkError("manifest", rel, f"Duplicate path in manifest: {rel!r}")
        if not isinstance(entry.get("size"), int) or entry["size"] < 0 or not _is_hex64(entry.get("sha256")):
            raise SdkError("manifest", rel, f"Invalid size/sha256 for {rel!r}")
        declared_paths.append(rel)
        declared_map[rel] = entry

    if declared_paths != sorted(declared_paths):
        raise SdkError("manifest", manifest_path, "Manifest files table is not sorted ascending by relative path")

    disk_files = _walk_real_files_no_symlinks(root, ignore_names={MANIFEST_FILENAME}, stage="file_set")
    if set(disk_files.keys()) != set(declared_map.keys()):
        missing = sorted(set(declared_map.keys()) - set(disk_files.keys()))
        extra = sorted(set(disk_files.keys()) - set(declared_map.keys()))
        raise SdkError("file_set", root, f"Sysroot file set drift: missing={missing}, extra={extra}")

    for rel in declared_paths:
        fpath = disk_files[rel]
        exp = declared_map[rel]
        actual_size = fpath.stat().st_size
        actual_sha = sha256_file(fpath)
        if actual_size != exp["size"] or actual_sha != exp["sha256"]:
            raise SdkError(
                "file_digest",
                rel,
                f"Content mismatch for {rel}: expected size={exp['size']} sha={exp['sha256']}, "
                f"got size={actual_size} sha={actual_sha}",
            )

    for req_hdr in REQUIRED_HEADERS:
        if req_hdr not in declared_map:
            raise SdkError("headers", req_hdr, f"Required OpenSSL header missing from sysroot: {req_hdr}")
    _check_opensslv_version(disk_files["include/openssl/opensslv.h"], manifest.get("openssl_version", ""))

    for versioned_lib, alias_lib, expected_soname in REQUIRED_SHARED_LIBS:
        if versioned_lib not in disk_files or alias_lib not in disk_files:
            raise SdkError("libs", versioned_lib, f"Missing {versioned_lib} or {alias_lib} in sysroot")
        v_bytes = disk_files[versioned_lib].read_bytes()
        a_bytes = disk_files[alias_lib].read_bytes()
        if v_bytes != a_bytes:
            raise SdkError(
                "so_alias",
                alias_lib,
                f"Unversioned {alias_lib} bytes differ from {versioned_lib}",
            )
        inspect_shared_lib_elf(disk_files[versioned_lib], expected_machine=EM_X86_64, expected_soname=expected_soname)
        inspect_shared_lib_elf(disk_files[alias_lib], expected_machine=EM_X86_64, expected_soname=expected_soname)

    return {
        "verified": True,
        "sysroot": str(root.resolve()),
        "manifest_sha256": actual_manifest_sha,
        "manifest": manifest,
    }


def target_env(
    sysroot: Path | str,
    sdk_sha256: str,
    target: str = DEFAULT_TARGET,
    *,
    expected_generation: str | None = None,
) -> dict:
    """Verify offline sysroot and return isolated target-scoped OpenSSL environment deltas."""
    verified = verify_sysroot(sysroot, sdk_sha256, target=target, expected_generation=expected_generation)
    root = Path(verified["sysroot"])
    inc_dir = str(root / "include")
    lib_dir = str(root / "lib")
    target_prefix = target.upper().replace("-", "_")

    delta = {
        "OPENSSL_INCLUDE_DIR": inc_dir,
        "OPENSSL_LIB_DIR": lib_dir,
        "OPENSSL_NO_VENDOR": "1",
        f"{target_prefix}_OPENSSL_INCLUDE_DIR": inc_dir,
        f"{target_prefix}_OPENSSL_LIB_DIR": lib_dir,
        f"{target_prefix}_OPENSSL_NO_VENDOR": "1",
    }
    return {
        "env": delta,
        "manifest": verified["manifest"],
        "manifest_sha256": verified["manifest_sha256"],
    }


sdk_env = target_env


def _load_aunix_cross(auto_lang_root: Path | None):
    ui_root = Path(__file__).resolve().parents[1]
    lang_root = Path(auto_lang_root).resolve() if auto_lang_root else (ui_root.parent / "auto-lang").resolve()
    cross_py = lang_root / "scripts" / "aunix_cross.py"
    if not cross_py.is_file():
        raise SdkError(
            "toolchain_module",
            cross_py,
            f"Missing X1 module aunix_cross.py under explicit auto-lang root {lang_root}",
        )
    spec = importlib.util.spec_from_file_location("aunix_cross_from_x1", str(cross_py))
    if spec is None or spec.loader is None:
        raise SdkError("toolchain_module", cross_py, "Failed to load spec for aunix_cross.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def probe_sdk_link(
    sysroot: Path | str,
    sdk_sha256: str,
    toolchain: Path | str,
    zig: Path | str,
    out_dir: Path | str,
    *,
    auto_lang_root: Path | None = None,
    expected_generation: str | None = None,
    extra_include_dirs: tuple[str | Path, ...] | list[str | Path] = (),
) -> dict:
    """Verify SDK + X1 toolchain, reject host header contamination, and link minimal OpenSSL C probe."""
    for raw_inc in extra_include_dirs:
        s = str(raw_inc)
        if s.startswith("/usr/") or s.startswith("/lib/") or "aarch64" in s:
            raise SdkError(
                "host_contamination",
                s,
                f"Rejected contaminated host/ARM include directory: {s!r}",
            )

    sdk_bundle = target_env(sysroot, sdk_sha256, expected_generation=expected_generation)
    cross_mod = _load_aunix_cross(auto_lang_root)
    cross_bundle = cross_mod.target_env(toolchain, zig)

    proc_env = cross_mod.merge_env(
        os.environ,
        cross_bundle["env"],
        sdk_bundle["env"],
        unset=cross_bundle["unset"],
    )

    out_root = Path(out_dir).resolve()
    bin_dir = out_root / "bin"
    src_dir = out_root / "src"
    bin_dir.mkdir(parents=True, exist_ok=True)
    src_dir.mkdir(parents=True, exist_ok=True)

    probe_c = src_dir / "openssl_probe.c"
    probe_c.write_text(
        '#include <stdio.h>\n'
        '#include <openssl/ssl.h>\n'
        '#include <openssl/crypto.h>\n'
        '#include <openssl/opensslv.h>\n'
        'int main(void) {\n'
        '    const SSL_METHOD* m = TLS_method();\n'
        '    SSL_CTX* ctx = SSL_CTX_new(m);\n'
        '    unsigned long runtime_ver = OpenSSL_version_num();\n'
        '    unsigned long compile_ver = (unsigned long)OPENSSL_VERSION_NUMBER;\n'
        '    printf("compile_ver=0x%lx runtime_ver=0x%lx ctx=%d\\n", compile_ver, runtime_ver, ctx != NULL ? 1 : 0);\n'
        '    if (ctx != NULL) SSL_CTX_free(ctx);\n'
        '    return ctx != NULL ? 0 : 2;\n'
        '}\n',
        encoding="utf-8",
    )

    probe_bin = bin_dir / "openssl-probe"
    depfile = out_root / "openssl-probe.d"
    cc_wrapper = proc_env["CC_x86_64_unknown_linux_gnu"]
    inc_dir = sdk_bundle["env"]["OPENSSL_INCLUDE_DIR"]
    lib_dir = sdk_bundle["env"]["OPENSSL_LIB_DIR"]
    cmd = [
        cc_wrapper,
        f"-I{inc_dir}",
        *[f"-I{d}" for d in extra_include_dirs],
        "-MD",
        "-MF",
        str(depfile),
        str(probe_c),
        f"-L{lib_dir}",
        "-v",
        "-lssl",
        "-lcrypto",
        "-o",
        str(probe_bin),
    ]
    proc = subprocess.run(cmd, env=proc_env, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if proc.returncode != 0:
        raise SdkError("probe_link", probe_bin, f"Failed linking OpenSSL probe (rc={proc.returncode}): {proc.stderr.strip()}")

    depfile_headers: list[str] = []
    inc_prefix = str(Path(inc_dir).resolve()) + "/"
    if depfile.is_file():
        raw_dep = depfile.read_text(encoding="utf-8", errors="replace").replace("\\\n", " ")
        _, _, rhs = raw_dep.partition(":")
        for tok in rhs.split():
            if tok == str(probe_c) or tok.endswith("/openssl_probe.c"):
                continue
            depfile_headers.append(tok)
            if (
                tok.startswith("/usr/include")
                or tok.startswith("/lib/aarch64")
                or tok.startswith("/usr/lib/aarch64")
                or "aarch64-linux-gnu" in tok
            ):
                raise SdkError(
                    "host_contamination",
                    tok,
                    f"Contaminated host/ARM header recorded in depfile: {tok!r}",
                )
            if "/openssl/" in tok and not str(Path(tok).resolve()).startswith(inc_prefix):
                raise SdkError(
                    "host_contamination",
                    tok,
                    f"OpenSSL header resolved outside SDK include dir {inc_dir}: {tok!r}",
                )
        if not any(tok.endswith("/openssl/ssl.h") and str(Path(tok).resolve()).startswith(inc_prefix) for tok in depfile_headers):
            raise SdkError(
                "probe_headers",
                depfile,
                f"Expected SDK openssl/ssl.h under {inc_dir} in depfile {depfile}",
            )

    link_trace = [
        line.strip()
        for line in (proc.stdout + "\n" + proc.stderr).splitlines()
        if ("ld.lld" in line or "libssl" in line or "libcrypto" in line)
    ]
    lib_resolved = str(Path(lib_dir).resolve())
    trace_joined = "\n".join(link_trace)
    for expected_so in (f"{lib_resolved}/libssl.so", f"{lib_resolved}/libcrypto.so"):
        if expected_so not in trace_joined:
            raise SdkError(
                "probe_link_trace",
                expected_so,
                f"Expected {expected_so} in ld.lld link trace",
            )
    elf_info = cross_mod.verify_x86_64_elf(probe_bin)
    needed = set(elf_info.get("needed", []))
    if "libssl.so.3" not in needed or "libcrypto.so.3" not in needed:
        raise SdkError(
            "probe_needed",
            probe_bin,
            f"Linked probe missing expected NEEDED libraries libssl.so.3/libcrypto.so.3; got {sorted(needed)}",
        )

    report = {
        "schema_version": SCHEMA_VERSION,
        "probe_bin": str(probe_bin),
        "probe_sha256": sha256_file(probe_bin),
        "manifest_sha256": sdk_bundle["manifest_sha256"],
        "toolchain_fingerprint": cross_bundle["fingerprint"],
        "elf": elf_info,
        "depfile_headers": depfile_headers,
        "link_trace": link_trace,
    }
    (out_root / "openssl-probe-report.json").write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return report


def _build_cli() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Offline Aunix x86_64 OpenSSL SDK importer and verifier")
    sub = parser.add_subparsers(dest="command", required=True)

    p_imp = sub.add_parser("import", help="Validate Aunix SDK source.json bundle and import atomically")
    p_imp.add_argument("--source", required=True, type=Path)
    p_imp.add_argument("--out", required=True, type=Path)
    p_imp.add_argument("--expected-generation", default=None)

    p_ver = sub.add_parser("verify", help="Verify offline sysroot directory against independent --sdk-sha256")
    p_ver.add_argument("--sysroot", required=True, type=Path)
    p_ver.add_argument("--sdk-sha256", required=True)
    p_ver.add_argument("--expected-generation", default=None)

    p_prb = sub.add_parser("probe", help="Verify SDK + X1 toolchain and cross-link minimal OpenSSL C probe")
    p_prb.add_argument("--sysroot", required=True, type=Path)
    p_prb.add_argument("--sdk-sha256", required=True)
    p_prb.add_argument("--toolchain", required=True, type=Path)
    p_prb.add_argument("--zig", required=True, type=Path)
    p_prb.add_argument("--out", required=True, type=Path)
    p_prb.add_argument("--auto-lang-root", default=None, type=Path)
    p_prb.add_argument("--expected-generation", default=None)
    p_prb.add_argument("--extra-include-dir", action="append", default=[], dest="extra_include_dirs")

    return parser


def main(argv: list[str] | None = None) -> int:
    args = _build_cli().parse_args(argv)
    try:
        if args.command == "import":
            res = import_sdk(args.source, args.out, expected_generation=args.expected_generation)
            print(json.dumps(res, indent=2, sort_keys=True))
            return 0
        if args.command == "verify":
            res = verify_sysroot(args.sysroot, args.sdk_sha256, expected_generation=args.expected_generation)
            print(
                json.dumps(
                    {
                        "verified": True,
                        "sysroot": res["sysroot"],
                        "manifest_sha256": res["manifest_sha256"],
                        "system_generation": res["manifest"]["system_generation"],
                    },
                    indent=2,
                    sort_keys=True,
                )
            )
            return 0
        if args.command == "probe":
            res = probe_sdk_link(
                args.sysroot,
                args.sdk_sha256,
                args.toolchain,
                args.zig,
                args.out,
                auto_lang_root=args.auto_lang_root,
                expected_generation=args.expected_generation,
                extra_include_dirs=args.extra_include_dirs,
            )
            print(json.dumps(res, indent=2, sort_keys=True))
            return 0
    except SdkError as exc:
        print(f"ERROR {exc}", file=sys.stderr)
        return 2
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
