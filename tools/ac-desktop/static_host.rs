// Static AC desktop owner. All business actions, including projections, are
// linked functions. Steady state only reads fields in the AC change bitmap.
use auto_ui_runtime::ui::{
    desktop_protocol::native_theme_carrier::NativeThemeCarrier, style::theme,
};

fn install_generated_ui_host() {
    auto_host_runtime::set_ui_host_install_hook(auto_ui_runtime::install_ui_host_capabilities);
    auto_ui_runtime::install_ui_host_capabilities();
}

#[derive(Clone, Debug)]
enum AcProperty {
    Int(i32),
    Bool(bool),
    Str(String),
}

#[derive(Debug)]
struct AcHost {
    module: ac_static::Guest,
    epoch: u64,
    cache: Vec<Option<AcProperty>>,
    stored: Vec<String>,
    version: i64,
    path: std::path::PathBuf,
    #[cfg(ac_sync_metrics)]
    sync_reads: usize,
    #[cfg(ac_sync_metrics)]
    sync_events: usize,
    #[cfg(ac_sync_metrics)]
    sync_writes: usize,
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

impl AcHost {
    fn open() -> Result<Self, String> {
        let path = std::path::PathBuf::from(
            std::env::var_os("AUTO_VM_STORAGE_FILE").ok_or("No local state directory")?,
        );
        Self::open_at(path)
    }

    fn open_at(path: std::path::PathBuf) -> Result<Self, String> {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        let initial = read_state(&path)?;
        let mut module = ac_static::Guest::open()?;
        let mut stored = Vec::with_capacity(AC_STORAGE_KEYS.len());
        let mut ac = module.enter()?;
        for &key in AC_STORAGE_KEYS {
            let value = initial.get(key).and_then(serde_json::Value::as_str).unwrap_or("");
            ac.storage_set(key, value)?;
            stored.push(value.to_owned());
        }
        let version = ac.version();
        drop(ac);
        Ok(Self {
            path,
            version,
            module,
            stored,
            cache: vec![None; AC_DEPENDENCIES.len()],
            epoch: 0,
            #[cfg(ac_sync_metrics)]
            sync_reads: 0,
            #[cfg(ac_sync_metrics)]
            sync_events: 0,
            #[cfg(ac_sync_metrics)]
            sync_writes: 0,
        })
    }

    fn event(
        &mut self,
        call: impl FnOnce(&mut ac_static::Session<'_>) -> Result<(), String>,
        sync: impl FnOnce(&ac_static::Session<'_>, ac_static::Dirty) -> Result<ac_static::Dirty, String>,
    ) -> Result<ac_static::Dirty, String> {
        let mut ac = self.module.enter()?;
        call(&mut ac)?;
        let dirty = ac.take_dirty()?;
        #[cfg(ac_sync_metrics)]
        let start = ac.reads();
        let changed = sync(&ac, dirty)?;
        #[cfg(ac_sync_metrics)]
        {
            self.sync_events += 1;
            self.sync_reads += ac.reads() - start;
        }
        let version = ac.version();
        let mut updates = Vec::new();
        if self.version != version {
            for (index, &key) in AC_STORAGE_KEYS.iter().enumerate() {
                let value = ac.storage_get(key)?;
                if self.stored[index] != value {
                    updates.push((index, value));
                }
            }
        }
        // Never perform I/O or call the UI while holding the runtime lock.
        drop(ac);
        self.epoch = self.epoch.wrapping_add(1);
        self.invalidate(changed);
        if !updates.is_empty() {
            self.flush(updates).map_err(|e| format!("cannot save AC state: {e}"))?;
        }
        self.version = version;
        Ok(changed)
    }

    fn invalidate(&mut self, changed: ac_static::Dirty) {
        for (entry, mask) in self.cache.iter_mut().zip(AC_DEPENDENCIES) {
            if entry.is_some() && changed.intersects(mask) {
                *entry = None;
            }
        }
    }

    fn property(
        &mut self,
        index: usize,
        compute: impl FnOnce(&mut ac_static::Session<'_>) -> Result<AcProperty, String>,
    ) -> AcProperty {
        self.cache[index].get_or_insert_with(|| {
            self.module.enter().and_then(|mut ac| compute(&mut ac))
                .unwrap_or_else(|e| panic!("AC projection {index}: {e}"))
        }).clone()
    }

    fn flush(&mut self, updates: Vec<(usize, String)>) -> Result<(), Box<dyn std::error::Error>> {
        // Windows explicitly opened on one profile can save distinct keys.
        // Serialize only the file read/merge/replace, not native rendering.
        static SAVE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _save = SAVE.lock().unwrap_or_else(|poison| poison.into_inner());
        let dir = self.path.parent().filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."));
        std::fs::create_dir_all(dir)?;
        let mut data = read_state(&self.path)?;
        for (index,value) in &updates {
            data.insert(AC_STORAGE_KEYS[*index].into(), serde_json::Value::String(value.clone()));
        }
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, &data)?;
        file.persist(&self.path)?;
        for (index,value) in updates {
            self.stored[index] = value;
        }
        #[cfg(ac_sync_metrics)]
        { self.sync_writes += 1; }
        Ok(())
    }
}
