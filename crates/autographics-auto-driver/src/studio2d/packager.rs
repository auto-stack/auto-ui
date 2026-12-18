//! Deterministic `.pck` archive packager (`AGEPCK01`) + export manifest & SHA-256 verifier
//! for Desktop / Web distribution (`W2D-10`).

use std::fs;
use std::path::{Path, PathBuf};

use agp::assets::{
    strip_embedded_pck_len, AssetSource, PckAssetSource, AGE_EXE_TRAILER_MAGIC,
};
use agp::renderer::capture::sha256_hex;
use serde::{Deserialize, Serialize};

pub const PCK_MAGIC: &[u8; 8] = b"AGEPCK01";
pub const EXPORT_MANIFEST_SCHEMA: &str = "age.export_manifest/1";

/// Target distribution template recorded into `export_manifest.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportPlatform {
    #[default]
    DesktopWin64,
    LinuxX64,
    WebWasm,
}

/// One packed file slice inside an `.pck` bundle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PckEntry {
    pub path: String,
    pub offset: u64,
    pub size: u64,
    pub sha256: String,
}

/// Signed export metadata paired with a `.pck` package.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportManifest {
    pub schema: String,
    pub magic: String,
    pub title: String,
    pub platform: ExportPlatform,
    pub entry_point: String,
    pub total_bytes: u64,
    pub pck_sha256: String,
    pub entries: Vec<PckEntry>,
}

/// Packs a 2D project workspace into a deterministic binary `.pck` + `ExportManifest` JSON.
pub struct PckPackager;

impl PckPackager {
    pub fn pack_dir(
        src_dir: &Path,
        title: &str,
        platform: ExportPlatform,
        entry_point: &str,
        out_pck: &Path,
        out_manifest: &Path,
    ) -> Result<ExportManifest, String> {
        let (full_pck, manifest) = Self::build_pck_bytes(
            src_dir,
            title,
            platform,
            entry_point,
            false,
        )?;

        if let Some(p) = out_pck.parent() {
            fs::create_dir_all(p).map_err(|e| format!("packager mkdir: {e}"))?;
        }
        fs::write(out_pck, &full_pck)
            .map_err(|e| format!("packager write {}: {e}", out_pck.display()))?;

        if let Some(p) = out_manifest.parent() {
            fs::create_dir_all(p).map_err(|e| format!("packager mkdir manifest: {e}"))?;
        }
        let m_bytes = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| format!("packager serialize manifest: {e}"))?;
        fs::write(out_manifest, m_bytes)
            .map_err(|e| format!("packager write manifest {}: {e}", out_manifest.display()))?;

        Ok(manifest)
    }

    pub fn build_pck_bytes(
        src_dir: &Path,
        title: &str,
        platform: ExportPlatform,
        entry_point: &str,
        exclude_runtime_artifacts: bool,
    ) -> Result<(Vec<u8>, ExportManifest), String> {
        if !src_dir.is_dir() {
            return Err(format!("packager: {} is not a directory", src_dir.display()));
        }
        let mut rel_files = Vec::new();
        collect_files_sorted(src_dir, src_dir, exclude_runtime_artifacts, &mut rel_files)?;
        rel_files.sort();

        // Build binary table + payload sequentially in deterministic lexicographical order
        let mut header = Vec::from(*PCK_MAGIC);
        header.extend_from_slice(&(rel_files.len() as u32).to_le_bytes());

        struct StagedFile {
            rel: String,
            bytes: Vec<u8>,
            sha256: String,
        }
        let mut staged = Vec::with_capacity(rel_files.len());
        let mut index_size = header.len();
        for rel in rel_files {
            let bytes = fs::read(src_dir.join(&rel))
                .map_err(|e| format!("packager read {rel}: {e}"))?;
            let sha256 = sha256_hex(&bytes);
            // Index entry layout: [path_len u16 LE | path UTF-8 | offset u64 LE | size u64 LE]
            index_size += 2 + rel.len() + 8 + 8;
            staged.push(StagedFile { rel, bytes, sha256 });
        }

        let mut payload = Vec::new();
        let mut entries = Vec::with_capacity(staged.len());
        let mut cursor = index_size as u64;
        for f in staged {
            let sz = f.bytes.len() as u64;
            header.extend_from_slice(&(f.rel.len() as u16).to_le_bytes());
            header.extend_from_slice(f.rel.as_bytes());
            header.extend_from_slice(&cursor.to_le_bytes());
            header.extend_from_slice(&sz.to_le_bytes());
            entries.push(PckEntry {
                path: f.rel,
                offset: cursor,
                size: sz,
                sha256: f.sha256,
            });
            payload.extend_from_slice(&f.bytes);
            cursor += sz;
        }

        let mut full_pck = Vec::with_capacity(header.len() + payload.len());
        full_pck.extend_from_slice(&header);
        full_pck.extend_from_slice(&payload);

        let manifest = ExportManifest {
            schema: EXPORT_MANIFEST_SCHEMA.into(),
            magic: String::from_utf8_lossy(PCK_MAGIC).into_owned(),
            title: title.into(),
            platform,
            entry_point: entry_point.into(),
            total_bytes: full_pck.len() as u64,
            pck_sha256: sha256_hex(&full_pck),
            entries,
        };
        Ok((full_pck, manifest))
    }

    /// Locates the `age-2d-window(.exe)` runtime template binary relative to `current_exe()`.
    pub fn find_runtime_template_exe() -> Result<PathBuf, String> {
        let exe_name = if cfg!(windows) {
            "age-2d-window.exe"
        } else {
            "age-2d-window"
        };
        let cur = std::env::current_exe()
            .map_err(|e| format!("export_exe: current_exe failed: {e}"))?;
        let mut cands = Vec::new();
        if let Some(dir) = cur.parent() {
            cands.push(dir.join(exe_name));
            cands.push(dir.join("release").join(exe_name));
        }
        if let Ok(cwd) = std::env::current_dir() {
            cands.push(cwd.join("crates/autographics-auto-driver/target/release").join(exe_name));
            cands.push(cwd.join("target/release").join(exe_name));
        }
        for c in &cands {
            if c.is_file() {
                return Ok(c.clone());
            }
        }
        Err(format!(
            "export_exe: unable to find runtime template {exe_name} (searched {})",
            cands
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }

    /// Bundles a 2D project directly into a self-booting standalone desktop `.exe`
    /// by appending `[AGEPCK01 | offset u64 LE | size u64 LE | b"AGEEXE01"]` to `template_exe`.
    pub fn export_standalone_exe(
        src_dir: &Path,
        title: &str,
        template_exe: &Path,
        out_exe: &Path,
    ) -> Result<ExportManifest, String> {
        if !template_exe.is_file() {
            return Err(format!(
                "export_exe: missing runtime template {}",
                template_exe.display()
            ));
        }
        let tpl_raw = fs::read(template_exe)
            .map_err(|e| format!("export_exe read template {}: {e}", template_exe.display()))?;
        let stub_len = strip_embedded_pck_len(&tpl_raw);
        let (pck_bytes, manifest) = Self::build_pck_bytes(
            src_dir,
            title,
            if cfg!(windows) {
                ExportPlatform::DesktopWin64
            } else {
                ExportPlatform::LinuxX64
            },
            "project.json",
            true,
        )?;

        let pck_offset = stub_len as u64;
        let pck_size = pck_bytes.len() as u64;
        let mut combined = Vec::with_capacity(stub_len + pck_bytes.len() + 24);
        combined.extend_from_slice(&tpl_raw[..stub_len]);
        combined.extend_from_slice(&pck_bytes);
        combined.extend_from_slice(&pck_offset.to_le_bytes());
        combined.extend_from_slice(&pck_size.to_le_bytes());
        combined.extend_from_slice(AGE_EXE_TRAILER_MAGIC);

        if let Some(p) = out_exe.parent() {
            fs::create_dir_all(p).map_err(|e| format!("export_exe mkdir: {e}"))?;
        }
        fs::write(out_exe, &combined)
            .map_err(|e| format!("export_exe write {}: {e}", out_exe.display()))?;

        let embedded = PckAssetSource::from_embedded_exe(out_exe)?
            .ok_or_else(|| format!("export_exe: trailer missing after writing {}", out_exe.display()))?;
        if embedded.entry_count() != manifest.entries.len() {
            return Err(format!(
                "export_exe: verified entry count {} != manifest {}",
                embedded.entry_count(),
                manifest.entries.len()
            ));
        }
        Ok(manifest)
    }

    /// Validates an `.pck` archive & paired `ExportManifest` via header, file SHA-256 & per-entry hashes.
    pub fn verify_pck(pck_path: &Path, manifest_path: &Path) -> Result<usize, String> {
        let raw_pck = fs::read(pck_path)
            .map_err(|e| format!("verify_pck read {}: {e}", pck_path.display()))?;
        let raw_manifest = fs::read(manifest_path)
            .map_err(|e| format!("verify_pck read {}: {e}", manifest_path.display()))?;
        let manifest: ExportManifest = serde_json::from_slice(&raw_manifest)
            .map_err(|e| format!("verify_pck parse manifest: {e}"))?;

        if raw_pck.len() < PCK_MAGIC.len() || &raw_pck[..PCK_MAGIC.len()] != PCK_MAGIC {
            return Err("verify_pck: invalid AGEPCK01 header".into());
        }
        if sha256_hex(&raw_pck) != manifest.pck_sha256 {
            return Err("verify_pck: pck file sha256 mismatch".into());
        }
        for e in &manifest.entries {
            let start = e.offset as usize;
            let end = start.saturating_add(e.size as usize);
            let slice = raw_pck
                .get(start..end)
                .ok_or_else(|| format!("verify_pck: entry {} out of bounds", e.path))?;
            if sha256_hex(slice) != e.sha256 {
                return Err(format!("verify_pck: entry {} sha256 mismatch", e.path));
            }
        }
        Ok(manifest.entries.len())
    }
}

fn collect_files_sorted(
    root: &Path,
    dir: &Path,
    exclude_runtime_artifacts: bool,
    out: &mut Vec<String>,
) -> Result<(), String> {
    let mut rd: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("read_dir {}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .collect();
    rd.sort_by_key(|e| e.file_name());
    for entry in rd {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".git"
            || name == "target"
            || name == "studio_out"
            || (exclude_runtime_artifacts
                && matches!(
                    name.as_str(),
                    "runner" | "out" | "out_web" | "saves" | "__pycache__"
                ))
        {
            continue;
        }
        if p.is_dir() {
            collect_files_sorted(root, &p, exclude_runtime_artifacts, out)?;
        } else if p.is_file() {
            if exclude_runtime_artifacts
                && (name.ends_with(".exe")
                    || name.ends_with(".pck")
                    || name.ends_with(".cmd")
                    || name.ends_with(".bat")
                    || name.ends_with(".rs")
                    || name == "Cargo.toml"
                    || name == "Cargo.lock")
            {
                continue;
            }
            let rel = p
                .strip_prefix(root)
                .map_err(|e| format!("strip_prefix: {e}"))?
                .to_string_lossy()
                .replace('\\', "/");
            out.push(rel);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn pck_packager_packs_and_verifies_deterministic_roundtrip() {
        let mut dir = std::env::temp_dir();
        let uniq = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        dir.push(format!("age_pck_test_{uniq}"));
        let src = dir.join("proj");
        fs::create_dir_all(src.join("assets")).unwrap();
        fs::write(src.join("project.json"), br#"{"title":"Demo"}"#).unwrap();
        fs::write(src.join("assets/tile.dat"), b"\x01\x02\x03\x04").unwrap();

        let pck = dir.join("dist/game.pck");
        let man = dir.join("dist/export_manifest.json");
        let manifest = PckPackager::pack_dir(
            &src,
            "Demo",
            ExportPlatform::DesktopWin64,
            "project.json",
            &pck,
            &man,
        )
        .unwrap();
        assert_eq!(manifest.entries.len(), 2);
        let verified = PckPackager::verify_pck(&pck, &man).unwrap();
        assert_eq!(verified, 2);

        // Tamper detection check
        let mut bytes = fs::read(&pck).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF;
        fs::write(&pck, &bytes).unwrap();
        assert!(PckPackager::verify_pck(&pck, &man).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_standalone_exe_roundtrip_and_zero_rust() {
        let mut dir = std::env::temp_dir();
        let uniq = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        dir.push(format!("age_exe_export_test_{uniq}"));
        let src = dir.join("proj");
        fs::create_dir_all(src.join("scripts")).unwrap();
        fs::create_dir_all(src.join("runner")).unwrap();
        fs::write(src.join("project.json"), br#"{"title":"MyGame"}"#).unwrap();
        fs::write(src.join("scripts/main.at"), b"fn main() int { return 0 }").unwrap();
        fs::write(src.join("runner/ignored.rs"), b"fn rust_must_skip() {}").unwrap();
        fs::write(src.join("OldGame.exe"), b"MZOLD").unwrap();

        let tpl = dir.join("tpl_window.exe");
        fs::write(&tpl, b"MZ_FAKE_WINDOW_STUB_BODY_FOR_TEST").unwrap();
        let out_exe = dir.join("dist/MyGame.exe");
        let man = PckPackager::export_standalone_exe(&src, "MyGame", &tpl, &out_exe).unwrap();
        assert_eq!(man.entries.len(), 2);
        assert!(man.entries.iter().any(|e| e.path == "project.json"));
        assert!(man.entries.iter().any(|e| e.path == "scripts/main.at"));
        assert!(!man.entries.iter().any(|e| e.path.ends_with(".rs") || e.path.ends_with(".exe")));

        // Re-exporting from an already-packed exe strips old trailer cleanly
        let out_exe2 = dir.join("dist/MyGame2.exe");
        let man2 = PckPackager::export_standalone_exe(&src, "MyGame", &out_exe, &out_exe2).unwrap();
        assert_eq!(man2.entries.len(), 2);
        assert_eq!(fs::metadata(&out_exe).unwrap().len(), fs::metadata(&out_exe2).unwrap().len());

        let _ = fs::remove_dir_all(&dir);
    }
}
