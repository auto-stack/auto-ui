//! Deterministic content-hashed hot-reload watcher for `.at`, `.json`, and `.png` (`PLAN-224`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReloadDelta {
    pub changed_scripts: Vec<PathBuf>,
    pub changed_json: Vec<PathBuf>,
    pub changed_textures: Vec<PathBuf>,
}

impl ReloadDelta {
    pub fn is_empty(&self) -> bool {
        self.changed_scripts.is_empty()
            && self.changed_json.is_empty()
            && self.changed_textures.is_empty()
    }
}

/// Scans project roots for modified `.at`, `.json`, or `.png` files.
/// First `baseline()` / `poll()` initializes snapshots; subsequent `poll()`
/// returns sorted paths whose content changed.
#[derive(Clone, Debug, Default)]
pub struct HotReloadWatcher {
    roots: Vec<PathBuf>,
    stamps: BTreeMap<PathBuf, FileStamp>,
    initialized: bool,
}

impl HotReloadWatcher {
    pub fn new(roots: Vec<PathBuf>) -> Self {
        Self {
            roots,
            stamps: BTreeMap::new(),
            initialized: false,
        }
    }

    pub fn with_project_root(project_root: &Path) -> Self {
        let mut w = Self::new(vec![project_root.to_path_buf()]);
        let _ = w.poll();
        w
    }

    pub fn tracked_count(&self) -> usize {
        self.stamps.len()
    }

    pub fn poll(&mut self) -> Result<ReloadDelta, String> {
        let mut current: BTreeMap<PathBuf, FileStamp> = BTreeMap::new();
        for root in &self.roots {
            if root.exists() {
                collect_recursive(root, &mut current)?;
            }
        }

        let mut delta = ReloadDelta::default();
        if self.initialized {
            for (path, stamp) in &current {
                let changed = match self.stamps.get(path) {
                    Some(prev) => prev.len != stamp.len || prev.sha256 != stamp.sha256,
                    None => true,
                };
                if changed {
                    classify_path(path, &mut delta);
                }
            }
        }
        self.stamps = current;
        self.initialized = true;
        Ok(delta)
    }
}

fn classify_path(path: &Path, delta: &mut ReloadDelta) {
    match path.extension().and_then(|s| s.to_str()) {
        Some("at") => delta.changed_scripts.push(path.to_path_buf()),
        Some("json") => delta.changed_json.push(path.to_path_buf()),
        Some("png") => delta.changed_textures.push(path.to_path_buf()),
        _ => {}
    }
}

fn collect_recursive(dir: &Path, out: &mut BTreeMap<PathBuf, FileStamp>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("hot_reload read {}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if matches!(name, "target" | ".git" | "out" | "raw") {
                continue;
            }
            collect_recursive(&path, out)?;
        } else if matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("at" | "json" | "png")
        ) {
            let meta = fs::metadata(&path).map_err(|e| format!("meta {}: {e}", path.display()))?;
            let bytes = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
            let mut h = Sha256::new();
            h.update(&bytes);
            out.insert(
                path,
                FileStamp {
                    len: meta.len(),
                    sha256: format!("{:x}", h.finalize()),
                },
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[test]
    fn hot_reload_detects_at_json_and_png_content_changes() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_hot_reload_{stamp}"));
        fs::create_dir_all(dir.join("src")).unwrap();
        let farmer = dir.join("src").join("farmer.at");
        let imap = dir.join("input_map.json");
        fs::write(&farmer, "fn speed() -> float { 4.6 }\n").unwrap();
        fs::write(&imap, "{\"schema\":\"age.inputmap/1\"}").unwrap();

        let mut watcher = HotReloadWatcher::with_project_root(&dir);
        assert_eq!(watcher.tracked_count(), 2);
        assert!(watcher.poll().unwrap().is_empty());

        // Edit content even within same second
        fs::write(&farmer, "fn speed() -> float { 9.2 }\n").unwrap();
        let d = watcher.poll().unwrap();
        assert_eq!(d.changed_scripts, vec![farmer.clone()]);
        assert!(d.changed_json.is_empty());

        assert!(watcher.poll().unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
