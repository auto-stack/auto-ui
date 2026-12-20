//! Inherited pipes only, scoped to Launcher and Syslog by the parent desktop.
use super::AceStateValue;
use std::io::Write;

// The desktop uses one ACE tool process per window. Only full snapshots
// travel downstream. A busy renderer needs the newest one, not a backlog.
static SNAPSHOT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn accept_surface_snapshot(line: &str) {
    if !enabled() {
        return;
    }
    if let Ok(body) = serde_json::from_str::<String>(line) {
        *SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(body);
    }
}

// Launch receipts from the desktop, newest last. Each is the payload after the
// `autoos.launch.result\t` prefix: `<id>\t<status>\t<detail>`.
static RECEIPTS: std::sync::Mutex<Vec<String>> =
    std::sync::Mutex::new(Vec::new());

pub fn accept_surface_receipt(line: &str) {
    if !enabled() {
        return;
    }
    if let Some(payload) = line.strip_prefix("autoos.launch.result\t") {
        if let Ok(mut queue) = RECEIPTS.lock() {
            queue.push(payload.to_string());
        }
    }
}

fn enabled() -> bool {
    std::env::var("AUTO_UI_IN_DESKTOP").as_deref() == Ok("1")
        && matches!(
            std::env::var("AUTO_OS_SURFACE").as_deref(),
            Ok("028-launcher" | "039-syslog")
        )
}

pub(super) struct SurfaceClient {
    launcher: bool,
    sent: i32,
}

impl SurfaceClient {
    pub(super) fn connect() -> Option<Self> {
        enabled().then(|| Self {
            launcher: std::env::var("AUTO_OS_SURFACE").as_deref() == Ok("028-launcher"),
            sent: 0,
        })
    }

    pub(super) fn receive(&self) -> Option<String> {
        SNAPSHOT.try_lock().ok()?.take()
    }

    /// One pending `autoos.launch.result` payload, launcher only.
    pub(super) fn receive_receipt(&self) -> Option<String> {
        if !self.launcher {
            return None;
        }
        let mut queue = RECEIPTS.try_lock().ok()?;
        if queue.is_empty() {
            return None;
        }
        Some(queue.remove(0))
    }

    pub(super) fn publish(&mut self, states: &[(String, AceStateValue)]) {
        if !self.launcher {
            return;
        }
        let get = |field: &str| states.iter().find(|s| s.0 == field).map(|s| &s.1);
        let Some(AceStateValue::Int(seq)) = get("launch_seq") else {
            return;
        };
        if *seq == self.sent {
            return;
        }
        let Some(AceStateValue::Str(cmd)) = get("__desktop_cmd") else {
            return;
        };
        let Some(id) = cmd.strip_prefix("launch\t") else {
            return;
        };
        if !id.is_empty() && !id.contains(char::is_control) {
            let mut stdout = std::io::stdout().lock();
            if writeln!(stdout, "autoos.launch\t{id}")
                .and_then(|_| stdout.flush())
                .is_ok()
            {
                self.sent = *seq;
            }
        }
    }
}
