//! ACE out-of-process app dispatch contract and ledger (VM-free).

/// PLAN-064 B-HOST-I: Input to a host-supplied ACE launcher for spawning
/// `launch:"ace"` child processes docked into native desktop slots.
#[derive(Clone, Debug)]
pub struct AceLaunch {
    /// Desktop registry app identifier.
    pub app: String,
    /// Out-of-process child identity (`outproc_child_identity`).
    pub child_name: String,
    /// Window title resolved from registry.
    pub title: String,
    /// Resolved frontend `.at` source entry path.
    pub entry: Option<std::path::PathBuf>,
}

/// PLAN-064 B-HOST-I: Host launcher closure returning the command to spawn.
pub type AceLauncher =
    std::sync::Arc<dyn Fn(&AceLaunch) -> Result<std::process::Command, String> + Send + Sync>;

/// PLAN-064 B-HOST-I: Ledger record for a docked/exited ACE app instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AceAppRecord {
    pub app: String,
    pub pid: u32,
    pub slot: Option<u64>,
    pub hwnd: Option<isize>,
    /// Set only after the desktop accepted an application DisplayList.
    pub rq_surface: Option<u64>,
    pub title: String,
    pub state: AceAppState,
    pub generation: u32,
    pub activations: u32,
    pub daemon_url: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AceAppState {
    /// Launched, awaiting a validated first frame or native window.
    Starting,
    /// Child process is running and docked in a desktop slot.
    Docked,
    /// Child process exited and slot was reclaimed.
    Exited,
}

static ACE_LEDGER: std::sync::OnceLock<std::sync::RwLock<Vec<AceAppRecord>>> =
    std::sync::OnceLock::new();

/// Snapshot the process-wide ACE dispatch ledger.
pub fn ace_dispatch_ledger() -> Vec<AceAppRecord> {
    ACE_LEDGER
        .get()
        .and_then(|l| l.read().ok())
        .map(|g| g.clone())
        .unwrap_or_default()
}

/// Update the process-wide ACE dispatch ledger.
pub fn publish_ace_ledger(records: &[AceAppRecord]) {
    if let Ok(mut ledger) = ACE_LEDGER
        .get_or_init(|| std::sync::RwLock::new(Vec::new()))
        .write()
    {
        *ledger = records.to_vec();
    }
}

static ACE_PENDING_LAUNCHES: std::sync::OnceLock<std::sync::Mutex<Vec<String>>> =
    std::sync::OnceLock::new();

/// Enqueue an ACE app launch/activation request for host consumption.
pub fn request_ace_launch(app: impl Into<String>) {
    if let Ok(mut queue) = ACE_PENDING_LAUNCHES
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
    {
        queue.push(app.into());
    }
}

/// Drain pending ACE app launch/activation requests.
pub fn take_pending_ace_launches() -> Vec<String> {
    ACE_PENDING_LAUNCHES
        .get()
        .and_then(|q| q.lock().ok())
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default()
}

static CLOSE_SLOTS: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

/// Close by slot so a delayed request cannot close a replacement generation.
pub fn request_ace_close(slot: u64) {
    CLOSE_SLOTS.lock().unwrap().push(slot);
}

pub(crate) fn take_pending_closes() -> Vec<u64> {
    std::mem::take(&mut *CLOSE_SLOTS.lock().unwrap())
}

/// PLAN-064 B-HOST-I: Named prefix for ACE dispatch failures.
pub const ACE_DISPATCH_ERROR_PREFIX: &str = "ace-dispatch:";
