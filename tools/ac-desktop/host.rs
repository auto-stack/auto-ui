// AC desktop host. This file is linked only in the AC target. The module
// ships inside the executable and is materialized only for the Windows loader.
mod guest;
use auto_ui_runtime::ui::{
    desktop_protocol::native_theme_carrier::NativeThemeCarrier, style::theme,
};
use guest::{Guest, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug)]
struct AcHost {
    // Dropping the library before TempDir is essential on Windows.
    module: Guest,
    _dir: tempfile::TempDir,
    cache: BTreeMap<&'static str, Value>,
    stored: BTreeMap<&'static str, String>,
    state: PathBuf,
}
impl AcHost {
    fn open() -> Result<Self, String> {
        let dir = tempfile::Builder::new()
            .prefix("autoui-ac-")
            .tempdir()
            .map_err(|e| e.to_string())?;
        let dll = dir.path().join("app.acmod.dll");
        let file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&dll)
            .map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut &file, include_bytes!(env!("AUTO_AC_LIBRARY")))
            .map_err(|e| e.to_string())?;
        drop(file);
        let mut module = Guest::load_path(guest::RECEIPT, &dll)?;
        let state = PathBuf::from(
            std::env::var_os("AUTO_VM_STORAGE_FILE").ok_or("No local state directory")?,
        );
        let mut stored = BTreeMap::new();
        let initial = read_state(&state)?;
        for &key in STORAGE_KEYS {
            let value = initial
                .get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            if !value.is_empty() {
                module.storage_set(key, value)?;
            }
            stored.insert(key, value.to_owned());
        }
        Ok(Self {
            module,
            _dir: dir,
            stored,
            state,
            cache: BTreeMap::new(),
        })
    }

    fn event(&mut self, name: &str, args: &[Value]) -> Result<(), String> {
        self.module
            .dispatch(name, args)
            .map_err(|e| format!("{name}: {e}"))?;
        self.cache.clear();
        let mut updates = Vec::new();
        for &key in STORAGE_KEYS {
            let value = self.module.storage_get(key)?;
            if self.stored.get(key) != Some(&value) {
                updates.push((key, value));
            }
        }
        if !updates.is_empty() {
            self.persist(&updates)
                .map_err(|e| format!("cannot save state: {e}"))?;
            self.stored.extend(updates);
        }
        Ok(())
    }

    fn property(&mut self, name: &'static str, slot: &str) -> Value {
        if let Some(value) = self.cache.get(name) {
            return value.clone();
        }
        self.module
            .dispatch(name, &[])
            .unwrap_or_else(|e| panic!("AC projection {name}: {e}"));
        let value = self.module.read(slot).expect("AC projection result");
        self.cache.insert(name, value.clone());
        value
    }

    fn persist(&self, updates: &[(&str, String)]) -> Result<(), Box<dyn std::error::Error>> {
        let dir = self
            .state
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."));
        std::fs::create_dir_all(dir)?;
        let mut state = read_state(&self.state)?;
        for (key, value) in updates {
            state.insert((*key).to_string(), serde_json::Value::String(value.clone()));
        }
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, &state)?;
        file.persist(&self.state)?;
        Ok(())
    }
}
fn read_state(
    path: &std::path::Path,
) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    match std::fs::read(path) {
        Ok(buf) => serde_json::from_slice(&buf)
            .map_err(|e| format!("invalid state at {}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(e.to_string()),
    }
}
fn install_generated_ui_host() {
    auto_host_runtime::set_ui_host_install_hook(auto_ui_runtime::install_ui_host_capabilities);
    auto_ui_runtime::install_ui_host_capabilities();
}
