//! Opt-in desktop preference writer. A successful finish is the persistence
//! barrier. Forced termination can lose uncommitted changes. Synchronous host
//! services (e.g. credentials and inter-process signals) do not use this queue.
use auto_host_runtime::state_file::{atomic_write, try_with_lock};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Default)]
struct Pending {
    local: HashMap<String, Arc<str>>,
    dirty: HashSet<String>,
    closing: bool,
}

type Shared = Arc<(Mutex<Pending>, Condvar)>;

pub struct DesktopStorage {
    shared: Shared,
    worker: Mutex<Option<JoinHandle<io::Result<()>>>>,
}

impl DesktopStorage {
    pub fn open(path: PathBuf) -> io::Result<Self> {
        let shared = Shared::default();
        let queue = shared.clone();
        let worker = thread::Builder::new()
            .name("desktop-preferences".into())
            .spawn(move || write_loop(&path, &queue))?;
        Ok(Self {
            shared,
            worker: Mutex::new(Some(worker)),
        })
    }

    /// Untouched keys continue through the normal host getter.
    pub fn local(&self, key: &str) -> Option<String> {
        self.shared
            .0
            .lock()
            .unwrap()
            .local
            .get(key)
            .map(|s| s.to_string())
    }

    pub fn set(&self, key: &str, value: &str) {
        let mut pending = self.shared.0.lock().unwrap();
        assert!(!pending.closing, "desktop storage already closed");
        if pending.local.get(key).map(AsRef::as_ref) != Some(value) {
            pending.local.insert(key.into(), value.into());
        }
        // Verify equal values against disk in case another process changed one.
        if pending.dirty.insert(key.into()) {
            self.shared.1.notify_one();
        }
    }

    /// After stopping producers, wait for all batches and report I/O failures.
    pub fn finish(&self) -> io::Result<()> {
        let mut worker = self.worker.lock().unwrap();
        if let Some(thread) = worker.take() {
            self.shared.0.lock().unwrap().closing = true;
            self.shared.1.notify_one();
            return thread
                .join()
                .map_err(|_| io::Error::other("preference writer panicked"))?;
        }
        Ok(())
    }
}

impl Drop for DesktopStorage {
    fn drop(&mut self) {
        if let Err(error) = self.finish() {
            eprintln!("Could not save desktop preferences: {error}");
        }
    }
}

fn write_loop(path: &Path, shared: &Shared) -> io::Result<()> {
    let (lock, signal) = &**shared;
    let mut batch = HashMap::new();
    let mut retry = false;
    loop {
        let mut pending = lock.lock().unwrap();
        if batch.is_empty() {
            pending = signal
                .wait_while(pending, |p| !p.closing && p.dirty.is_empty())
                .unwrap();
        } else if !pending.closing {
            // A newer value supersedes a failed one. Bound retry frequency.
            pending = signal
                .wait_timeout_while(pending, Duration::from_millis(100), |p| !p.closing)
                .unwrap()
                .0;
        }
        let closing = pending.closing;
        let Pending { local, dirty, .. } = &mut *pending;
        for key in dirty.drain() {
            let value = local[&key].clone();
            batch.insert(key, value);
        }
        drop(pending);
        if batch.is_empty() {
            return Ok(());
        }
        match commit(path, &batch) {
            Ok(()) => {
                batch.clear();
                retry = false;
            }
            Err(e) if closing && retry => return Err(e),
            Err(e) => {
                if !retry {
                    eprintln!("Retrying desktop preference write: {e}");
                }
                retry = true;
            }
        }
    }
}

fn commit(path: &Path, batch: &HashMap<String, Arc<str>>) -> io::Result<()> {
    try_with_lock(path, Duration::from_millis(500), || {
        let mut disk: HashMap<String, String> = match std::fs::read(path) {
            Ok(raw) => match serde_json::from_slice(&raw) {
                Ok(map) => map,
                Err(_) => {
                    atomic_write(&path.with_extension("json.corrupt.bak"), &raw)?;
                    HashMap::new()
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => HashMap::new(),
            Err(error) => return Err(error),
        };
        let mut changed = false;
        for (key, value) in batch {
            if disk.get(key).map(String::as_str) != Some(value.as_ref()) {
                changed = true;
                disk.insert(key.clone(), value.to_string());
            }
        }
        if changed {
            atomic_write(path, &serde_json::to_vec_pretty(&disk)?)?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use auto_host_runtime::state_file::lock_path_for;

    #[test]
    fn latest_write_survives_inflight_batch_and_external_keys() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("state.json");
        let guard = lock_path_for(&file);
        std::fs::write(&guard, b"").unwrap(); // Created but not yet populated.
        let writer = DesktopStorage::open(file.clone()).unwrap();
        writer.set("n", "first");
        thread::sleep(Duration::from_millis(30));
        for i in 0..100 {
            writer.set("n", &i.to_string());
        }
        writer.set("mode", "程序员");
        assert_eq!(writer.local("n").as_deref(), Some("99"));
        assert!(writer.local("other").is_none());
        std::fs::write(&file, br#"{"other":"from another writer"}"#).unwrap();
        std::fs::remove_file(guard).unwrap();
        writer.finish().unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!(
            saved,
            serde_json::json!({"n":"99","mode":"程序员","other":"from another writer"})
        );
    }

    #[test]
    fn failed_writer_does_not_overwrite_or_report_success() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("state.json");
        std::fs::write(&file, br#"{"keep":"intact"}"#).unwrap();
        let guard = lock_path_for(&file);
        std::fs::write(&guard, b"").unwrap(); // Created but not yet populated.
        let writer = DesktopStorage::open(file.clone()).unwrap();
        writer.set("k", "v");
        assert!(writer.finish().is_err());
        assert_eq!(std::fs::read(&file).unwrap(), br#"{"keep":"intact"}"#);
        assert!(guard.exists());
    }

    #[test]
    fn corrupt_input_is_backed_up_and_drop_drains() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("state.json");
        std::fs::write(&file, b"{broken").unwrap();
        let writer = DesktopStorage::open(file.clone()).unwrap();
        writer.set("k", "v");
        drop(writer);
        assert_eq!(
            std::fs::read(file.with_extension("json.corrupt.bak")).unwrap(),
            b"{broken"
        );
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!(saved["k"], "v");
    }

    #[test]
    fn transient_write_error_retries_without_another_set() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("state.json");
        std::fs::create_dir(&file).unwrap();
        let writer = DesktopStorage::open(file.clone()).unwrap();
        writer.set("k", "v");
        thread::sleep(Duration::from_millis(50));
        std::fs::remove_dir(&file).unwrap();
        for _ in 0..100 {
            if file.is_file() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(file.is_file());
        writer.finish().unwrap();
    }
}
