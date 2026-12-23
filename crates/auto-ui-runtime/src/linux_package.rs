//! Shared auto.app/1 admission rules for the package builder and the desktop.
//! The launcher may render a separate XDG menu. Its command is never the
//! executable field of the desktop file embedded in a checked A2R package.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

pub const AUNIX_RELEASE_STATUS: &str = "digest-only-unsigned-m3-w2";
pub const PACKAGE_MANIFEST_SCHEMA: &str = "auto.app/1";

static PACKAGED_APP: OnceLock<bool> = OnceLock::new();
static PINNED_NATIVE_LIBS: OnceLock<&'static [(&'static str, &'static str)]> = OnceLock::new();

/// Register an emitted Linux package binary and its build-time pinned native
/// sidecar digests. Called at startup by emitted A2R crates so direct binary
/// execution has an immutable anchor independent of `package-manifest.json`.
pub fn register_packaged_app(pinned_native_libs: &'static [(&'static str, &'static str)]) {
    let _ = PACKAGED_APP.set(true);
    let _ = PINNED_NATIVE_LIBS.set(pinned_native_libs);
    #[cfg(target_os = "linux")]
    {
        auto_terminal_core::install_package_sidecar_verifier(verify_packaged_autoterm_core);
        if !pinned_native_libs.is_empty() {
            if let Err(err) = verify_packaged_native_libs_startup(pinned_native_libs) {
                eprintln!("[package-verify] {err}");
                std::process::exit(1);
            }
        }
    }
}

/// Fail closed at packaged-app startup before opening any window, calling
/// `dlopen`, or spawning a PTY.
#[cfg(target_os = "linux")]
pub fn verify_packaged_native_libs_startup(
    pinned_native_libs: &[(&str, &str)],
) -> Result<(), String> {
    if pinned_native_libs.is_empty() {
        return Ok(());
    }
    let has_autoterm = pinned_native_libs
        .iter()
        .any(|(path, _)| *path == "lib/libautoterm_core.so");
    if has_autoterm && std::env::var_os("AUTOTERM_ENGINE_DLL").is_some() {
        return Err("rejecting AUTOTERM_ENGINE_DLL override in packaged mode".to_string());
    }
    let exe = std::env::current_exe()
        .map_err(|e| format!("package.native_lib: current_exe failed: {e}"))?;
    for (rel_path, pinned_sha) in pinned_native_libs {
        match verify_packaged_native_lib_for_exe(&exe, rel_path, Some(pinned_sha))? {
            Some(_) => {}
            None => {
                return Err(format!(
                    "package.native_lib: pinned `{rel_path}` missing from package-manifest.json"
                ));
            }
        }
    }
    Ok(())
}

/// True if this binary was emitted as a packaged Linux app OR resides inside
/// a package layout (`<pkg>/bin/<exe>` with `<pkg>/package-manifest.json`).
pub fn is_packaged_app() -> bool {
    if PACKAGED_APP.get().copied().unwrap_or(false) {
        return true;
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().and_then(|p| p.parent()).map(|r| r.join("package-manifest.json")))
        .is_some_and(|m| m.is_file())
}

fn pinned_sha256_for(rel_path: &str) -> Option<&'static str> {
    PINNED_NATIVE_LIBS
        .get()?
        .iter()
        .find(|(path, _)| *path == rel_path)
        .map(|(_, sha)| *sha)
}

/// Declared native dynamic library shipped inside a checked Linux package.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NativeLibEntry {
    pub path: String,
    pub arch: String,
    pub abi: String,
    pub sha256: String,
}

#[derive(Debug, Deserialize)]
struct ManifestHeader {
    schema: String,
    entry: String,
    arch: String,
    abi: String,
    elf_sha256: String,
    #[serde(default)]
    native_libs: Vec<NativeLibEntry>,
}

fn sha256_file_hex(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut h = Sha256::new();
    h.update(&bytes);
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn is_lower_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Validate that a declared native library path is a safe relative path under `lib/`.
pub fn validate_safe_native_lib_rel_path(rel: &str) -> Result<PathBuf, String> {
    if rel.is_empty() || rel.contains('\\') || rel.contains('\0') {
        return Err(format!("package.native_lib: invalid path `{rel}`"));
    }
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(format!("package.native_lib: path `{rel}` must be relative"));
    }
    let mut parts = Vec::new();
    for comp in p.components() {
        match comp {
            Component::Normal(part) => parts.push(part),
            _ => {
                return Err(format!(
                    "package.native_lib: path `{rel}` contains forbidden component"
                ))
            }
        }
    }
    if parts.len() < 2 || parts[0] != "lib" {
        return Err(format!(
            "package.native_lib: path `{rel}` must reside under `lib/`"
        ));
    }
    Ok(p.to_path_buf())
}

/// Verify a packaged Linux executable's declared native library before `dlopen`.
/// Checks manifest schema, `entry` executable digest against `exe_path`, optional
/// build-time pinned digest `(rel_path, expected_sha256)`, symlink rejection,
/// canonical containment under `pkg_root`, and on-disk library SHA-256.
pub fn verify_packaged_native_lib_for_exe(
    exe_path: &Path,
    rel_path: &str,
    build_time_expected_sha256: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    let rel = validate_safe_native_lib_rel_path(rel_path)?;
    let pkg_root = exe_path
        .parent()
        .and_then(|p| p.parent())
        .ok_or_else(|| format!("package.native_lib: exe {} has no package root", exe_path.display()))?;
    let manifest_path = pkg_root.join("package-manifest.json");
    let manifest_bytes = fs::read(&manifest_path)
        .map_err(|e| format!("package.native_lib: read {}: {e}", manifest_path.display()))?;
    let manifest: ManifestHeader = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| format!("package.native_lib: parse {}: {e}", manifest_path.display()))?;
    if manifest.schema != PACKAGE_MANIFEST_SCHEMA {
        return Err(format!(
            "package.native_lib: unsupported manifest schema `{}`",
            manifest.schema
        ));
    }
    if !is_lower_hex64(&manifest.elf_sha256) {
        return Err("package.native_lib: invalid manifest elf_sha256".into());
    }
    let canon_root = fs::canonicalize(pkg_root)
        .map_err(|e| format!("package.native_lib: canonicalize root: {e}"))?;
    let canon_exe = fs::canonicalize(exe_path)
        .map_err(|e| format!("package.native_lib: canonicalize exe: {e}"))?;
    let declared_exe = pkg_root.join(&manifest.entry);
    let canon_declared_exe = fs::canonicalize(&declared_exe)
        .map_err(|e| format!("package.native_lib: canonicalize declared entry: {e}"))?;
    if canon_exe != canon_declared_exe || !canon_exe.starts_with(&canon_root) {
        return Err(format!(
            "package.native_lib: running exe {} does not match manifest entry `{}`",
            exe_path.display(),
            manifest.entry
        ));
    }
    // Note: `emit-aunix-a2r-app verify` and `launch-dev` verify `elf_sha256` on disk.
    // Skipping a full self-hash of the running binary avoids hashing a ~1.2 GiB debug
    // ELF on every startup; the sidecar digest is still bound to both the manifest and
    // the immutable compile-time `AUTO_LINUX_NATIVE_LIBS` pin in `.rodata`.

    let Some(entry) = manifest.native_libs.iter().find(|n| n.path == rel_path) else {
        return Ok(None);
    };
    if entry.arch != manifest.arch || entry.abi != manifest.abi {
        return Err(format!(
            "package.native_lib: `{rel_path}` arch/abi `{}/{}` != manifest `{}/{}`",
            entry.arch, entry.abi, manifest.arch, manifest.abi
        ));
    }
    if !is_lower_hex64(&entry.sha256) {
        return Err(format!(
            "package.native_lib: `{rel_path}` has invalid sha256 `{}`",
            entry.sha256
        ));
    }
    if let Some(pinned) = build_time_expected_sha256 {
        if !is_lower_hex64(pinned) || entry.sha256 != pinned {
            return Err(format!(
                "package.native_lib: `{rel_path}` manifest sha256 `{}` != build-time pin `{pinned}`",
                entry.sha256
            ));
        }
    }
    let lib_path = pkg_root.join(&rel);
    let meta = fs::symlink_metadata(&lib_path)
        .map_err(|e| format!("package.native_lib: missing `{}` ({e})", lib_path.display()))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(format!(
            "package.native_lib: `{}` must be a regular non-symlink file",
            lib_path.display()
        ));
    }
    let canon_lib = fs::canonicalize(&lib_path)
        .map_err(|e| format!("package.native_lib: canonicalize lib: {e}"))?;
    if !canon_lib.starts_with(&canon_root.join("lib")) {
        return Err(format!(
            "package.native_lib: `{}` escapes package lib/",
            lib_path.display()
        ));
    }
    let actual_lib_sha = sha256_file_hex(&canon_lib)?;
    if actual_lib_sha != entry.sha256 {
        return Err(format!(
            "package.native_lib: `{rel_path}` sha256 mismatch (expected {}, actual {actual_lib_sha})",
            entry.sha256
        ));
    }
    if let Some(pinned) = build_time_expected_sha256 {
        if actual_lib_sha != pinned {
            return Err(format!(
                "package.native_lib: `{rel_path}` sha256 mismatch (build-time pin {pinned}, actual {actual_lib_sha})"
            ));
        }
    }
    Ok(Some(canon_lib))
}

/// Pre-load verifier registered with `auto_terminal_core` for packaged Linux apps.
#[cfg(target_os = "linux")]
pub fn verify_packaged_autoterm_core(exe_path: &Path) -> Result<Option<PathBuf>, String> {
    let pinned = pinned_sha256_for("lib/libautoterm_core.so");
    verify_packaged_native_lib_for_exe(exe_path, "lib/libautoterm_core.so", pinned)
}

#[cfg(target_os = "linux")]
fn resolve_linux_autoterm_engine_inner(
    packaged: bool,
    exe_path: Option<&Path>,
    env_override: Option<&std::ffi::OsStr>,
    pinned_sha256: Option<&str>,
) -> Result<PathBuf, String> {
    if packaged {
        if env_override.is_some() {
            return Err(
                "rejecting AUTOTERM_ENGINE_DLL override in packaged mode".to_string(),
            );
        }
        let exe = exe_path.ok_or_else(|| "cannot determine current executable path".to_string())?;
        return match verify_packaged_native_lib_for_exe(
            exe,
            "lib/libautoterm_core.so",
            pinned_sha256,
        )? {
            Some(verified) => Ok(verified),
            None => Err(
                "package-manifest.json declares no verified lib/libautoterm_core.so".to_string(),
            ),
        };
    }
    if let Some(raw) = env_override {
        let p = PathBuf::from(raw);
        if !p.is_absolute() {
            return Err(format!(
                "non-absolute AUTOTERM_ENGINE_DLL rejected: {}",
                p.display()
            ));
        }
        return Ok(p);
    }
    let exe = exe_path.ok_or_else(|| "no engine path, expected absolute AUTOTERM_ENGINE_DLL".to_string())?;
    exe.parent()
        .and_then(|d| d.parent())
        .map(|r| r.join("lib/libautoterm_core.so"))
        .ok_or_else(|| "cannot resolve default lib/libautoterm_core.so path".to_string())
}

/// Resolve and (in packaged mode) verify `libautoterm_core.so` before `dlopen`.
/// Used directly by AutoTerm's Linux sidecar (`app/term.rs`).
#[cfg(target_os = "linux")]
pub fn resolve_linux_autoterm_engine() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().ok();
    let env_override = std::env::var_os("AUTOTERM_ENGINE_DLL");
    let packaged = is_packaged_app();
    let pinned = pinned_sha256_for("lib/libautoterm_core.so");
    resolve_linux_autoterm_engine_inner(packaged, exe.as_deref(), env_override.as_deref(), pinned)
}

pub fn verify_desktop_entry(text: &str, app_id: &str, binary: &str) -> Result<(), String> {
    let mut fields = [
        ("Type", "Application", false),
        ("X-AutoOS-AppId", app_id, false),
        ("X-AutoOS-Engine", "a2r", false),
        ("Exec", binary, false),
    ];
    let mut in_entry = false;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !in_entry && line == "[Desktop Entry]" {
            in_entry = true;
            continue;
        }
        if !in_entry || line.starts_with('[') {
            return Err("expected exactly one [Desktop Entry] group".into());
        }
        let (key, value) = line.split_once('=').ok_or("malformed desktop field")?;
        if let Some((name, expected, seen)) = fields.iter_mut().find(|f| f.0 == key.trim()) {
            if *seen || value.trim() != *expected {
                return Err(format!("duplicate or mismatched {name} (expected {expected})"));
            }
            *seen = true;
        }
    }
    if let Some((name, _, _)) = fields.iter().find(|f| !f.2) {
        return Err(format!("missing {name}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_and_launcher_have_distinct_commands() {
        let canonical = "[Desktop Entry]\nType=Application\nName=Counter\nExec=autonix-counter\n\
                         X-AutoOS-AppId=counter\nX-AutoOS-Engine=a2r\n";
        let check = |s: &str| verify_desktop_entry(s, "counter", "autonix-counter");
        check(canonical).unwrap();
        check(&canonical.replace('\n', "\r\n")).unwrap();
        for broken in [
            canonical.replace("Type=Application", "Type=Link"),
            canonical.replace("X-AutoOS-Engine=a2r", ""),
            canonical.replace("Engine=a2r", "Engine=av"),
            canonical.replace("AppId=counter", "AppId=other"),
            canonical.replace("Exec=autonix-counter", "Exec=autonix-counter-old"),
            canonical.replace("Exec=autonix-counter", "Exec=ui-desktop --launch-installed counter"),
            format!("{canonical}Exec=autonix-counter\n"),
            format!("{canonical}X-AutoOS-Engine=a2r\n"),
            format!("{canonical}[Desktop Entry]\n"),
        ] {
            assert!(check(&broken).is_err(), "{broken}");
        }
    }

    #[test]
    fn packaged_native_lib_verification_accepts_match_and_rejects_mutations() {
        let base = std::env::temp_dir().join(format!(
            "plan1445-lp-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let bin = base.join("bin");
        let lib = base.join("lib");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&lib).unwrap();
        let exe = bin.join("autonix-demo");
        let so = lib.join("libautoterm_core.so");
        fs::write(&exe, b"fake-exe-bytes").unwrap();
        fs::write(&so, b"fake-so-v1-bytes").unwrap();
        let exe_sha = sha256_file_hex(&exe).unwrap();
        let so_sha = sha256_file_hex(&so).unwrap();

        let manifest = serde_json::json!({
            "schema": PACKAGE_MANIFEST_SCHEMA,
            "app_id": "demo",
            "engine": "a2r",
            "entry": "bin/autonix-demo",
            "arch": "aarch64",
            "abi": "aarch64-unknown-linux-gnu",
            "render_modes": ["independent", "rq"],
            "services": [],
            "source_sha256": "0".repeat(64),
            "elf_sha256": exe_sha,
            "native_libs": [{
                "path": "lib/libautoterm_core.so",
                "arch": "aarch64",
                "abi": "aarch64-unknown-linux-gnu",
                "sha256": so_sha,
            }],
        });
        fs::write(
            base.join("package-manifest.json"),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();

        // Good package with matching build-time pin passes.
        let resolved = verify_packaged_native_lib_for_exe(
            &exe,
            "lib/libautoterm_core.so",
            Some(&so_sha),
        )
        .unwrap()
        .expect("matching native lib");
        assert_eq!(resolved, fs::canonicalize(&so).unwrap());

        // Replaced .so (same layout, different content) is rejected.
        fs::write(&so, b"fake-so-v0-old").unwrap();
        let err = verify_packaged_native_lib_for_exe(&exe, "lib/libautoterm_core.so", Some(&so_sha))
            .unwrap_err();
        assert!(err.contains("sha256 mismatch"), "{err}");

        // Missing .so is rejected.
        fs::remove_file(&so).unwrap();
        let err = verify_packaged_native_lib_for_exe(&exe, "lib/libautoterm_core.so", Some(&so_sha))
            .unwrap_err();
        assert!(err.contains("missing"), "{err}");

        // Restored .so but mismatched build-time pin (simulating tampered manifest) is rejected.
        fs::write(&so, b"fake-so-v0-old").unwrap();
        let old_sha = sha256_file_hex(&so).unwrap();
        let mut tampered_manifest = manifest.clone();
        tampered_manifest["native_libs"][0]["sha256"] = serde_json::json!(old_sha);
        fs::write(
            base.join("package-manifest.json"),
            serde_json::to_vec_pretty(&tampered_manifest).unwrap(),
        )
        .unwrap();
        let err = verify_packaged_native_lib_for_exe(&exe, "lib/libautoterm_core.so", Some(&so_sha))
            .unwrap_err();
        assert!(err.contains("build-time pin"), "{err}");

        // Bad relative path is rejected.
        assert!(validate_safe_native_lib_rel_path("../lib/a.so").is_err());
        assert!(validate_safe_native_lib_rel_path("bin/a.so").is_err());
        assert!(validate_safe_native_lib_rel_path("/abs/lib/a.so").is_err());

        // Restored original manifest and library pass again.
        fs::write(&so, b"fake-so-v1-bytes").unwrap();
        fs::write(
            base.join("package-manifest.json"),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
        assert!(
            verify_packaged_native_lib_for_exe(&exe, "lib/libautoterm_core.so", Some(&so_sha))
                .unwrap()
                .is_some()
        );

        #[cfg(target_os = "linux")]
        {
            // Packaged mode rejects AUTOTERM_ENGINE_DLL override even when pointing to a valid file.
            let err = resolve_linux_autoterm_engine_inner(
                true,
                Some(&exe),
                Some(std::ffi::OsStr::new("/tmp/other.so")),
                Some(&so_sha),
            )
            .unwrap_err();
            assert!(err.contains("override"), "{err}");

            // Packaged mode accepts matching exe + manifest + pin + lib.
            let ok = resolve_linux_autoterm_engine_inner(true, Some(&exe), None, Some(&so_sha))
                .unwrap();
            assert_eq!(ok, fs::canonicalize(&so).unwrap());

            // Dev mode rejects relative override and accepts absolute override.
            assert!(resolve_linux_autoterm_engine_inner(
                false,
                Some(&exe),
                Some(std::ffi::OsStr::new("relative.so")),
                None,
            )
            .is_err());
            assert_eq!(
                resolve_linux_autoterm_engine_inner(
                    false,
                    Some(&exe),
                    Some(std::ffi::OsStr::new("/abs/libautoterm_core.so")),
                    None,
                )
                .unwrap(),
                PathBuf::from("/abs/libautoterm_core.so")
            );
        }

        let _ = fs::remove_dir_all(&base);
    }
}
