//! Explicitly prepared AV checks. The verifier pins the manifest digest
//! externally. A missing page, stale input or rejected widget is a hard miss.
//! Normal product launches keep the source-driven route loader.

use super::*;
use crate::ui::ace_package_bridge::cache;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

const MANIFEST: &str = "av-routes-v1.json";
type Admission = std::thread::JoinHandle<Result<cache::RestoredBridge, String>>;

#[derive(Serialize, Deserialize)]
struct PreparedEntry {
    entry: String,
    key: String,
    handlers: RouteHandlers,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    application: String,
    sources: BTreeMap<PathBuf, String>,
    modules: BTreeSet<PathBuf>,
    backend: Option<PathBuf>,
    shell: PreparedEntry,
    table: RouteTable,
    paths: RouteModulePaths,
    pages: BTreeMap<String, PreparedEntry>,
}

pub(in crate::ui) struct PreparedEntries {
    dir: PathBuf,
    pages: BTreeMap<String, PreparedEntry>,
    admissions: Mutex<BTreeMap<String, Admission>>,
    root: OnceLock<cache::RestoredBridge>,
}

impl PreparedEntry {
    fn capture(bridge: &NodeDesktopBridge) -> Result<Self, String> {
        let Some(BridgeEngine::Package(engine)) = &bridge.engine else {
            return Err("ace.prepared: expected a checked AV package".into());
        };
        let key = engine
            .cache_key()
            .ok_or("ace.prepared: package was not persisted")?;
        Ok(Self {
            entry: bridge.path.clone(),
            key: key.to_owned(),
            handlers: bridge
                .package_route_handlers
                .clone()
                .ok_or("ace.prepared: expected a checked route view")?,
        })
    }

    fn load(
        &self,
        dir: &Path,
        entry: &str,
        instances: usize,
        pending: Option<Admission>,
        root: Option<&OnceLock<cache::RestoredBridge>>,
    ) -> Result<NodeDesktopBridge, String> {
        if self.entry != entry {
            return Err(format!("ace.prepared: entry mismatch for {entry}"));
        }
        let restored = if let Some(verified) = root.and_then(OnceLock::get) {
            if std::env::var_os("AUTO_AV_CACHE_DIAG").is_some() {
                eprintln!("[ace-prepared] remount entry={entry}");
            }
            verified.fresh_mount()
        } else if let Some(job) = pending {
            let started = std::time::Instant::now();
            let result = job
                .join()
                .map_err(|_| format!("ace.prepared: admission failed for {entry}"))??;
            if std::env::var_os("AUTO_AV_CACHE_DIAG").is_some() {
                eprintln!(
                    "[ace-prepared] entry={entry} wait_ms={}",
                    started.elapsed().as_millis()
                );
            }
            result
        } else {
            cache::restore_eager_by_key(dir, &self.key, entry)?
        };
        if let Some(slot) = root {
            slot.get_or_init(|| restored.fresh_mount());
        }
        let (engine, node) =
            PackageStateEngine::from_restored(entry, LegacyWidgetAlias::Accept, restored);
        let mut bridge =
            NodeDesktopBridge::from_package_engine(engine, node, entry, instances, None)?;
        bridge.set_route_controls(self.handlers.clone(), Vec::new());
        Ok(bridge)
    }
}

impl PreparedEntries {
    // Only decode and verify the immutable programs. Construct and mount
    // the actual instances on the UI thread when their routes activate.
    fn begin(&mut self, path: &str) -> Result<(), String> {
        let page = self
            .pages
            .get(path)
            .ok_or_else(|| format!("ace.prepared: route {path:?} is not in the manifest"))?;
        let dir = self.dir.clone();
        let entry = page.entry.clone();
        let key = page.key.clone();
        let job = std::thread::Builder::new()
            .name("ace-verify-page".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(move || cache::restore_eager_by_key(&dir, &key, &entry))
            .map_err(|e| e.to_string())?;
        self.admissions
            .get_mut()
            .unwrap()
            .insert(path.to_owned(), job);
        Ok(())
    }

    pub(in crate::ui) fn restore_page(
        &self,
        path: &str,
        entry: &str,
        instances: usize,
    ) -> Result<NodeDesktopBridge, String> {
        let pending = self
            .admissions
            .lock()
            .map_err(|_| "ace.prepared: admission lock")?
            .remove(path);
        self.pages
            .get(path)
            .ok_or_else(|| format!("ace.prepared: route {path:?} is not in the manifest"))?
            .load(
                &self.dir,
                entry,
                instances,
                pending,
                (path == "/").then_some(&self.root),
            )
    }
}

impl Drop for PreparedEntries {
    fn drop(&mut self) {
        if let Ok(jobs) = self.admissions.get_mut() {
            for (_, job) in std::mem::take(jobs) {
                let _ = job.join();
            }
        }
    }
}

fn verification_dir() -> Result<PathBuf, String> {
    let dir = std::env::var_os("AUTO_AV_CACHE_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or("ace.prepared: provide an absolute, private AUTO_AV_CACHE_DIR")?;
    if std::env::var("AUTO_AV_LAZY").as_deref() != Ok("0")
        || std::env::var("AUTO_UI_ENGINE").as_deref() != Ok("ace")
        || cache::resolve_cache_dir().as_deref() != Some(&dir)
    {
        return Err(
            "ace.prepared: needs AUTO_UI_ENGINE=ace, AUTO_AV_LAZY=0 and active cache".into(),
        );
    }
    Ok(dir)
}

fn file_id(path: &Path) -> Result<String, String> {
    std::fs::read(path)
        .map(|bytes| cache::sha256_hex(&bytes))
        .map_err(|e| format!("ace.prepared: cannot read {}: {e}", path.display()))
}

fn modules(front: &[PathBuf], back: &[PathBuf]) -> Result<BTreeSet<PathBuf>, String> {
    front
        .iter()
        .chain(back)
        .map(|path| path.canonicalize().map_err(|e| e.to_string()))
        .collect()
}

/// Prepare a shell and an explicit set of concrete route paths without
/// opening sessions, performing application HTTP requests or running Init.
pub fn prepare_av_routes(entry: &Path, routes: &[String]) -> Result<String, String> {
    let dir = verification_dir()?;
    if std::env::var_os("AUTO_UI_AV_ROUTES_SHA256").is_some()
        || !routes.iter().any(|p| p == "/")
        || routes.iter().collect::<BTreeSet<_>>().len() != routes.len()
    {
        return Err("ace.prepared: use distinct routes including / with no consumer digest".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .next()
        .is_some()
    {
        return Err("ace.prepared: use a fresh, empty cache directory".into());
    }
    let app = std::path::absolute(entry).map_err(|e| e.to_string())?;
    on_widget_stack("prepare-routes", || {
        let guard = cache::begin_app_read_recording();
        let front = front_route_modules(&app)?;
        let back = back_dir_at_files(&app);
        let modules = modules(&front, &back)?;
        let source = cache::read_watched_string(&app).map_err(|e| e.to_string())?;
        let (units, paths) =
            crate::ui::ace_route::front_package_units_with(&app, &source, &front, &str::to_owned)?;
        let (mut bridge, backend) = NodeDesktopBridge::load_front_package_in(
            &app,
            units,
            1,
            paths,
            &str::to_owned,
            Some(&dir),
        )?;
        let shell = PreparedEntry::capture(&bridge)?;
        let desktop = bridge
            .routes
            .take()
            .ok_or("ace.prepared: expected a routed app")?;
        let mut pages = BTreeMap::new();
        for path in routes {
            let page = desktop.build_page(path, 1, false)?;
            pages.insert(path.clone(), PreparedEntry::capture(&page)?);
        }
        let mut files = guard.finish();
        files.extend(modules.iter().cloned());
        files.extend(desktop.paths.values().cloned());
        files.extend(backend.iter().cloned());
        files.insert(crate::ui::ace_source_prep::project_root_of(&app).join("pac.at"));
        let mut sources = BTreeMap::new();
        for file in files {
            let path = file
                .canonicalize()
                .map_err(|err| format!("{}: {err}", file.display()))?;
            sources.insert(path.clone(), file_id(&path)?);
        }
        let manifest = Manifest {
            application: cache::compute_app_fast_key(&app, APP_FAST_REWRITE_PROBE),
            sources,
            modules,
            backend,
            shell,
            table: desktop.table,
            paths: desktop.paths,
            pages,
        };
        let data = serde_json::to_vec(&manifest).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(MANIFEST), &data).map_err(|e| e.to_string())?;
        Ok(cache::sha256_hex(&data))
    })
}

fn checked_manifest(bytes: &[u8], expected: &str) -> Result<Manifest, String> {
    if !cache::sha256_hex(bytes).eq_ignore_ascii_case(expected) {
        return Err("ace.prepared: route manifest digest mismatch".into());
    }
    serde_json::from_slice(bytes).map_err(|e| e.to_string())
}

pub(super) fn restore(
    app: &Path,
    instances: usize,
    rewrite: &str,
    front: &[PathBuf],
    back: &[PathBuf],
) -> Result<NodeDesktopBridge, String> {
    let started = std::time::Instant::now();
    let dir = verification_dir()?;
    if std::env::var("ACE_NODE_DESKTOP_PREPARED_RUSTC").map_or(true, |id| id.is_empty())
        || std::env::var("AUTO_UI_BACK_TOPOLOGY").as_deref() != Ok("service")
        || crate::ui::ace_state_bridge::checked_back_split_base().is_none()
    {
        return Err("ace.prepared: use the prepared provider and checked service topology".into());
    }
    let expected = std::env::var("AUTO_UI_AV_ROUTES_SHA256").map_err(|e| e.to_string())?;
    let bytes =
        std::fs::read(dir.join(MANIFEST)).map_err(|e| format!("ace.prepared: manifest: {e}"))?;
    let manifest = checked_manifest(&bytes, &expected)?;
    if manifest.application != cache::compute_app_fast_key(app, rewrite)
        || manifest.modules != modules(front, back)?
    {
        return Err("ace.prepared: project identity or module list changed".into());
    }
    for (path, hash) in &manifest.sources {
        if file_id(path)? != *hash {
            return Err(format!("ace.prepared: source changed: {}", path.display()));
        }
    }
    if std::env::var_os("AUTO_AV_CACHE_DIAG").is_some() {
        eprintln!(
            "[ace-prepared] files={} routes={} verify_ms={}",
            manifest.sources.len(),
            manifest.pages.len(),
            started.elapsed().as_millis()
        );
    }
    let mut prepared = PreparedEntries {
        dir: dir.clone(),
        pages: manifest.pages,
        admissions: Default::default(),
        root: OnceLock::new(),
    };
    if let Ok(path) = std::env::var("AUTO_UI_AV_PREFETCH") {
        if path != "/" {
            prepared.begin(&path)?;
        }
    }
    prepared.begin("/")?;
    let mut bridge = manifest
        .shell
        .load(&dir, "app::app", instances, None, None)?;
    let mut desktop = DesktopRoutes::new(manifest.table, Vec::new(), manifest.paths);
    desktop.prepared = Some(prepared);
    bridge.routes = Some(Box::new(desktop));
    NodeDesktopBridge::attach_app_backend(&mut bridge, manifest.backend)?;
    Ok(bridge)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepared_routes_reject_substitution_before_opening_the_store() {
        let bytes = b"{}";
        let error = checked_manifest(bytes, &cache::sha256_hex(b"[]"))
            .err()
            .unwrap();
        assert!(error.contains("digest mismatch"));
        let entry = PreparedEntry {
            entry: "app::other".into(),
            key: String::new(),
            handlers: Default::default(),
        };
        let prepared = PreparedEntries {
            dir: PathBuf::new(),
            pages: BTreeMap::from([("/objects/1".to_owned(), entry)]),
            admissions: Default::default(),
            root: OnceLock::new(),
        };
        let reason = |path| prepared.restore_page(path, "app::detail", 1).err().unwrap();
        assert!(reason("/objects/1").contains("entry mismatch"));
        assert!(reason("/objects/2").contains("not in the manifest"));
    }
}
