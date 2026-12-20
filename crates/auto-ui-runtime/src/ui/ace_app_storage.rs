//! Per-app AV host storage: the process-wide `storage.get/set` table (see
//! `ace_widget_host::HOST_STORAGE`) is seeded from, and written through to,
//! `$XDG_STATE_HOME/autoos/<app_id>/storage.json` (`$HOME/.local/state` when
//! `XDG_STATE_HOME` is unset). `AUTO_UI_APP_STORAGE=0` disables both directions.
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// `AUTO_OS_APP_ID`, else the top-level `name:` of the nearest `pac.at`.
pub fn app_id(project_root: &Path) -> Option<String> {
    if let Ok(id) = std::env::var("AUTO_OS_APP_ID") {
        if !id.trim().is_empty() {
            return Some(id);
        }
    }
    let pac = std::fs::read_to_string(project_root.join("pac.at")).ok()?;
    let line = pac.lines().find(|l| l.trim_start().starts_with("name:"))?;
    let raw = line.trim_start().strip_prefix("name:")?.trim();
    let value = raw
        .strip_prefix('"')
        .and_then(|rest| rest.split_once('"').map(|(v, _)| v.to_string()))
        .or_else(|| {
            raw.strip_prefix('\'')
                .and_then(|rest| rest.split_once('\'').map(|(v, _)| v.to_string()))
        })
        .unwrap_or_else(|| raw.split("//").next().unwrap_or("").trim().to_string());
    (!value.is_empty() && !value.chars().any(char::is_control)).then_some(value)
}

fn base_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("XDG_STATE_HOME") {
        if Path::new(&dir).is_absolute() {
            return Some(PathBuf::from(dir));
        }
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".local/state"))
}

/// `<state>/autoos/<app_id>/storage.json`, or `None` when disabled or unnamed.
pub fn storage_path(project_root: &Path) -> Option<PathBuf> {
    if std::env::var("AUTO_UI_APP_STORAGE").as_deref() == Ok("0") {
        return None;
    }
    let dir = base_dir()?;
    let id = app_id(project_root)?;
    Some(dir.join("autoos").join(id).join("storage.json"))
}

/// Key -> last persisted string value. A missing or damaged file is empty.
pub fn load(path: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<BTreeMap<String, String>>(&text).ok())
        .unwrap_or_default()
}

/// Atomic replace: write a sibling temp file, flush, rename over the target.
pub fn save(path: &Path, fields: &BTreeMap<String, String>) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(serde_json::to_string(fields)?.as_bytes())?;
        file.sync_all()?;
    }
    let result = std::fs::rename(&tmp, path);
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// The app whose `storage.*` calls this process serves: unset, resolved to a
/// file, or resolved to "disabled". Fixed by the first call that finds a project
/// (the desktop runs one ACE tool process per app window).
static TARGET: std::sync::Mutex<Option<Option<PathBuf>>> = std::sync::Mutex::new(None);

/// Bind this process to the app owning `entry` and merge the persisted keys
/// into the live table. No-op when already bound or when no `pac.at` owns
/// `entry` (earlier loads of sub-components leave the app undecided).
pub fn bind(entry: &Path) {
    let target = {
        let mut slot = TARGET.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            *slot = ancestors_with_pac(entry).map(|root| storage_path(&root));
        }
        slot.clone()
    };
    let Some(path) = target.flatten() else { return };
    let mut map = super::ace_widget_host::host_storage();
    for (key, value) in load(&path) {
        map.entry(key).or_insert(value);
    }
}

/// Nearest directory of `entry` holding a `pac.at`, absolute.
fn ancestors_with_pac(entry: &Path) -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    let start = if entry.is_absolute() {
        entry.to_path_buf()
    } else {
        cwd.join(entry)
    };
    let start = if start.is_dir() { start.as_path().to_path_buf() } else { start.parent()?.to_path_buf() };
    start.ancestors().find(|dir| dir.join("pac.at").is_file()).map(Path::to_path_buf)
}

/// Write the live table to the bound state file. `None` when unbound or disabled.
pub fn persist(map: &BTreeMap<String, String>) -> Option<std::io::Result<()>> {
    let target = TARGET.lock().unwrap_or_else(|e| e.into_inner()).clone();
    target.flatten().map(|path| save(&path, map))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ace-app-storage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn save_then_load_round_trips_and_missing_file_is_empty() {
        let dir = scratch("roundtrip");
        let path = dir.join("nested").join("storage.json");
        assert!(load(&path).is_empty());
        let mut fields = BTreeMap::new();
        fields.insert("launcher.recent_apps.0".to_string(), "notes".to_string());
        fields.insert("clock.alarms.1".to_string(), "07:30\t工作日 \"早\"".to_string());
        save(&path, &fields).unwrap();
        assert_eq!(load(&path), fields);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn damaged_file_reads_as_empty_and_app_id_comes_from_pac() {
        let dir = scratch("damaged");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("storage.json");
        std::fs::write(&path, "{not json").unwrap();
        assert!(load(&path).is_empty());
        std::fs::write(dir.join("pac.at"), "// c\nname: \"notes-app\"\n").unwrap();
        assert_eq!(app_id(&dir).as_deref(), Some("notes-app"));
        assert_eq!(ancestors_with_pac(&dir.join("src").join("front").join("app.at")), Some(dir.clone()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
