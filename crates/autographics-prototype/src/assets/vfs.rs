//! Virtual File System (`AssetSource`) supporting transparent loading from
//! local project directories (`DirAssetSource`) or packed `AGEPCK01` archives
//! (`PckAssetSource`) with zero disk unpacking (`W2D-15`).

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

pub const AGE_PCK_MAGIC: &[u8; 8] = b"AGEPCK01";
pub const AGE_EXE_TRAILER_MAGIC: &[u8; 8] = b"AGEEXE01";
pub const AGE_EXE_TRAILER_SIZE: usize = 24;
pub const MAX_PCK_BYTES: usize = 256 * 1024 * 1024;

/// Normalizes and validates a relative VFS asset path, rejecting traversal or absolute paths.
pub fn normalize_vfs_rel(rel_path: &str) -> Result<String, String> {
    let replaced = rel_path.replace('\\', "/");
    let trimmed = replaced.trim_start_matches("./").trim_start_matches('/');
    if trimmed.is_empty() || trimmed.contains(':') {
        return Err(format!("vfs.path: invalid asset path {rel_path:?}"));
    }
    let p = Path::new(trimmed);
    let mut parts = Vec::new();
    for comp in p.components() {
        match comp {
            Component::Normal(s) => {
                let st = s.to_str().ok_or_else(|| format!("vfs.path: non-utf8 {rel_path:?}"))?;
                parts.push(st);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("vfs.path: traversal not allowed in {rel_path:?}"));
            }
        }
    }
    if parts.is_empty() {
        return Err(format!("vfs.path: empty path {rel_path:?}"));
    }
    Ok(parts.join("/"))
}

/// Abstract read-only asset source shared by TileSet, TileMap, Window2D & games.
pub trait AssetSource: Send + Sync {
    fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>, String>;
    fn exists(&self, rel_path: &str) -> bool;
    fn list_files(&self) -> Vec<String>;
    fn source_kind(&self) -> &'static str;

    fn read_to_string(&self, rel_path: &str) -> Result<String, String> {
        let bytes = self.read_bytes(rel_path)?;
        String::from_utf8(bytes).map_err(|e| format!("vfs.utf8 {rel_path:?}: {e}"))
    }

    fn entry_count(&self) -> usize {
        self.list_files().len()
    }

    fn root_path(&self) -> Option<&Path> {
        None
    }
}

/// Directory-backed VFS source reading safely beneath a project root.
#[derive(Clone, Debug)]
pub struct DirAssetSource {
    root: PathBuf,
}

impl DirAssetSource {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn resolve(&self, rel_path: &str) -> Result<PathBuf, String> {
        let norm = normalize_vfs_rel(rel_path)?;
        let mut out = self.root.clone();
        for seg in norm.split('/') {
            out.push(seg);
        }
        Ok(out)
    }
}

fn collect_rel_files(base: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_rel_files(base, &p, out);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(base) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

impl AssetSource for DirAssetSource {
    fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>, String> {
        let full = self.resolve(rel_path)?;
        fs::read(&full).map_err(|e| format!("vfs.dir.read {}: {e}", full.display()))
    }

    fn exists(&self, rel_path: &str) -> bool {
        self.resolve(rel_path).is_ok_and(|p| p.is_file())
    }

    fn list_files(&self) -> Vec<String> {
        let mut out = Vec::new();
        collect_rel_files(&self.root, &self.root, &mut out);
        out.sort();
        out
    }

    fn source_kind(&self) -> &'static str {
        "dir"
    }

    fn root_path(&self) -> Option<&Path> {
        Some(&self.root)
    }
}

/// Binary `AGEPCK01` archive VFS serving assets straight from memory without unpacking.
#[derive(Clone, Debug)]
pub struct PckAssetSource {
    path_label: PathBuf,
    entries: BTreeMap<String, Vec<u8>>,
}

impl PckAssetSource {
    pub fn from_file(pck_path: &Path) -> Result<Self, String> {
        let meta = fs::metadata(pck_path)
            .map_err(|e| format!("vfs.pck.stat {}: {e}", pck_path.display()))?;
        if meta.len() as usize > MAX_PCK_BYTES {
            return Err(format!("vfs.pck: {} exceeds MAX_PCK_BYTES", pck_path.display()));
        }
        let raw = fs::read(pck_path)
            .map_err(|e| format!("vfs.pck.read {}: {e}", pck_path.display()))?;
        Self::from_bytes_with_label(pck_path.to_path_buf(), &raw)
    }

    pub fn from_bytes(raw: &[u8]) -> Result<Self, String> {
        Self::from_bytes_with_label(PathBuf::from("<memory.pck>"), raw)
    }

    fn from_bytes_with_label(path_label: PathBuf, raw: &[u8]) -> Result<Self, String> {
        if raw.len() < 12 || &raw[..8] != AGE_PCK_MAGIC {
            return Err("vfs.pck: invalid AGEPCK01 header".into());
        }
        let count = u32::from_le_bytes(raw[8..12].try_into().unwrap()) as usize;
        let mut cursor = 12usize;
        let mut entries = BTreeMap::new();
        for idx in 0..count {
            if cursor + 2 > raw.len() {
                return Err(format!("vfs.pck: truncated entry #{idx} path_len"));
            }
            let path_len = u16::from_le_bytes(raw[cursor..cursor + 2].try_into().unwrap()) as usize;
            cursor += 2;
            if cursor + path_len + 16 > raw.len() {
                return Err(format!("vfs.pck: truncated index header for entry #{idx}"));
            }
            let raw_path = std::str::from_utf8(&raw[cursor..cursor + path_len])
                .map_err(|e| format!("vfs.pck: invalid utf8 path: {e}"))?;
            let norm = normalize_vfs_rel(raw_path)?;
            cursor += path_len;
            let offset = u64::from_le_bytes(raw[cursor..cursor + 8].try_into().unwrap()) as usize;
            let size = u64::from_le_bytes(raw[cursor + 8..cursor + 16].try_into().unwrap()) as usize;
            cursor += 16;
            let end = offset
                .checked_add(size)
                .ok_or_else(|| format!("vfs.pck: overflow on entry {norm:?}"))?;
            let slice = raw
                .get(offset..end)
                .ok_or_else(|| format!("vfs.pck: payload slice out of bounds for {norm:?}"))?;
            entries.insert(norm, slice.to_vec());
        }
        Ok(Self { path_label, entries })
    }

    pub fn pck_path(&self) -> &Path {
        &self.path_label
    }

    /// Reads an embedded `AGEPCK01` payload appended to the tail of a standalone `.exe`
    /// (`[exe_stub | AGEPCK01 | offset: u64 LE | size: u64 LE | b"AGEEXE01"]`).
    pub fn from_embedded_exe(exe_path: &Path) -> Result<Option<Self>, String> {
        let mut file = fs::File::open(exe_path)
            .map_err(|e| format!("vfs.exe.open {}: {e}", exe_path.display()))?;
        let file_len = file
            .metadata()
            .map_err(|e| format!("vfs.exe.stat {}: {e}", exe_path.display()))?
            .len();
        if file_len < AGE_EXE_TRAILER_SIZE as u64 {
            return Ok(None);
        }
        file.seek(SeekFrom::End(-(AGE_EXE_TRAILER_SIZE as i64)))
            .map_err(|e| format!("vfs.exe.seek_tail {}: {e}", exe_path.display()))?;
        let mut tail = [0u8; AGE_EXE_TRAILER_SIZE];
        file.read_exact(&mut tail)
            .map_err(|e| format!("vfs.exe.read_tail {}: {e}", exe_path.display()))?;
        if &tail[16..24] != AGE_EXE_TRAILER_MAGIC {
            return Ok(None);
        }
        let offset = u64::from_le_bytes(tail[0..8].try_into().unwrap());
        let size = u64::from_le_bytes(tail[8..16].try_into().unwrap());
        if size == 0 || size > MAX_PCK_BYTES as u64 {
            return Err(format!(
                "vfs.exe: embedded pck size {} out of range in {}",
                size,
                exe_path.display()
            ));
        }
        let expected_end = offset
            .checked_add(size)
            .and_then(|v| v.checked_add(AGE_EXE_TRAILER_SIZE as u64))
            .ok_or_else(|| format!("vfs.exe: offset overflow in {}", exe_path.display()))?;
        if expected_end != file_len {
            return Err(format!(
                "vfs.exe: corrupt trailer offsets ({offset}+{size}+24 != {file_len}) in {}",
                exe_path.display()
            ));
        }
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| format!("vfs.exe.seek_pck {}: {e}", exe_path.display()))?;
        let mut buf = vec![0u8; size as usize];
        file.read_exact(&mut buf)
            .map_err(|e| format!("vfs.exe.read_pck {}: {e}", exe_path.display()))?;
        Ok(Some(Self::from_bytes_with_label(exe_path.to_path_buf(), &buf)?))
    }
}

/// Returns the byte length of the clean executable stub before any appended `AGEEXE01` payload.
pub fn strip_embedded_pck_len(raw: &[u8]) -> usize {
    if raw.len() < AGE_EXE_TRAILER_SIZE {
        return raw.len();
    }
    let tail = &raw[raw.len() - AGE_EXE_TRAILER_SIZE..];
    if &tail[16..24] != AGE_EXE_TRAILER_MAGIC {
        return raw.len();
    }
    let offset = u64::from_le_bytes(tail[0..8].try_into().unwrap()) as usize;
    let size = u64::from_le_bytes(tail[8..16].try_into().unwrap()) as usize;
    if offset.saturating_add(size).saturating_add(AGE_EXE_TRAILER_SIZE) == raw.len() {
        offset
    } else {
        raw.len()
    }
}

impl AssetSource for PckAssetSource {
    fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>, String> {
        let norm = normalize_vfs_rel(rel_path)?;
        self.entries
            .get(&norm)
            .cloned()
            .ok_or_else(|| format!("vfs.pck: missing entry {norm:?}"))
    }

    fn exists(&self, rel_path: &str) -> bool {
        normalize_vfs_rel(rel_path)
            .ok()
            .is_some_and(|norm| self.entries.contains_key(&norm))
    }

    fn list_files(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    fn source_kind(&self) -> &'static str {
        "pck"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_agepck01(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut header = Vec::from(*AGE_PCK_MAGIC);
        header.extend_from_slice(&(files.len() as u32).to_le_bytes());
        let mut index_size = header.len();
        for (p, _) in files {
            index_size += 2 + p.len() + 8 + 8;
        }
        let mut payload = Vec::new();
        let mut cursor = index_size as u64;
        for (p, bytes) in files {
            let sz = bytes.len() as u64;
            header.extend_from_slice(&(p.len() as u16).to_le_bytes());
            header.extend_from_slice(p.as_bytes());
            header.extend_from_slice(&cursor.to_le_bytes());
            header.extend_from_slice(&sz.to_le_bytes());
            payload.extend_from_slice(bytes);
            cursor += sz;
        }
        header.extend_from_slice(&payload);
        header
    }

    #[test]
    fn dir_and_pck_vfs_read_identical_bytes_and_reject_corrupt_header() {
        let dir = std::env::temp_dir().join(format!("age_vfs_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        let bytes_a = br#"{"title":"windrest"}"#;
        let bytes_b = vec![1u8, 2, 3, 4, 250];
        fs::write(dir.join("project.json"), bytes_a).unwrap();
        fs::write(dir.join("sub/atlas.bin"), &bytes_b).unwrap();

        let raw_pck = build_agepck01(&[("project.json", bytes_a), ("sub/atlas.bin", &bytes_b)]);
        let dir_src = DirAssetSource::new(&dir);
        let pck_src = PckAssetSource::from_bytes(&raw_pck).unwrap();

        assert_eq!(dir_src.source_kind(), "dir");
        assert_eq!(pck_src.source_kind(), "pck");
        assert_eq!(dir_src.read_bytes("project.json").unwrap(), pck_src.read_bytes("./project.json").unwrap());
        assert_eq!(dir_src.read_bytes("sub/atlas.bin").unwrap(), pck_src.read_bytes("sub\\atlas.bin").unwrap());
        assert!(pck_src.exists("sub/atlas.bin"));
        assert!(!pck_src.exists("missing.json"));
        assert_eq!(dir_src.list_files(), pck_src.list_files());

        assert!(PckAssetSource::from_bytes(b"BADMAGIC1234").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vfs_rejects_parent_traversal_and_truncated_pck_entries() {
        let pck_src = PckAssetSource::from_bytes(&build_agepck01(&[("a.txt", b"ok")])).unwrap();
        assert!(pck_src.read_bytes("../secret.txt").is_err());
        assert!(pck_src.read_bytes("C:/Windows/win.ini").is_err());

        let mut truncated = build_agepck01(&[("a.txt", b"hello_world")]);
        truncated.pop();
        assert!(PckAssetSource::from_bytes(&truncated).is_err());
    }

    #[test]
    fn vfs_reads_embedded_exe_pck_and_strips_trailer() {
        let exe_path = std::env::temp_dir().join(format!("age_vfs_embed_{}.exe", std::process::id()));
        let stub = b"MZ_DUMMY_EXE_STUB_BYTES_0123456789";
        fs::write(&exe_path, stub).unwrap();
        assert!(PckAssetSource::from_embedded_exe(&exe_path).unwrap().is_none());
        assert_eq!(strip_embedded_pck_len(stub), stub.len());

        let pck = build_agepck01(&[("project.json", br#"{"title":"Embedded"}"#)]);
        let mut combined = Vec::from(&stub[..]);
        let offset = combined.len() as u64;
        let size = pck.len() as u64;
        combined.extend_from_slice(&pck);
        combined.extend_from_slice(&offset.to_le_bytes());
        combined.extend_from_slice(&size.to_le_bytes());
        combined.extend_from_slice(AGE_EXE_TRAILER_MAGIC);
        fs::write(&exe_path, &combined).unwrap();

        assert_eq!(strip_embedded_pck_len(&combined), stub.len());
        let loaded = PckAssetSource::from_embedded_exe(&exe_path)
            .unwrap()
            .expect("embedded pck detected");
        assert_eq!(loaded.read_bytes("project.json").unwrap(), br#"{"title":"Embedded"}"#);
        let _ = fs::remove_file(&exe_path);
    }
}
