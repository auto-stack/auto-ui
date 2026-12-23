//! Shared desktop surface pipe client (LAUNCHER-005 / PLAN-006).
//!
//! Inherited stdin/stdout pipes scoped strictly to `028-launcher` and
//! `039-syslog` when `AUTO_UI_IN_DESKTOP=1` and `AUTO_OS_SURFACE` matches.
//! Used by both checked AV (`ace_node_desktop`) and compiled A2R (`rust-ui` /
//! `checked-a2r`, independent Iced and RQ/Headless) so all four Spark window
//! modes share one wire implementation.
//!
//! Wire protocol (compatible with legacy LAUNCHER-005 hosts and clients):
//! - Downstream (host -> client stdin):
//!   - JSON string `"..."`: catalog/log snapshot (`HostSnapshot`)
//!   - `autoos.surface.caps\t<k=v ...>`: optional host capability advertisement
//!     (`launch_seq=1` enables request-sequence correlation on launch/receipt)
//!   - `autoos.launch.result\t<id>\t<status>\t<detail>[\t<seq>]`: launch receipt
//! - Uplink (client stdout -> host):
//!   - Legacy host: `autoos.launch\t<id>`
//!   - Sequenced host (`launch_seq=1`): `autoos.launch\t<id>\t<seq>`

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};

static SNAPSHOT: Mutex<Option<String>> = Mutex::new(None);
static RECEIPTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static CAPS_LAUNCH_SEQ: AtomicBool = AtomicBool::new(false);
static STDIN_CLOSED: AtomicBool = AtomicBool::new(false);
static STDIN_READER_STARTED: Once = Once::new();

pub fn enabled() -> bool {
    std::env::var("AUTO_UI_IN_DESKTOP").as_deref() == Ok("1")
        && matches!(
            std::env::var("AUTO_OS_SURFACE").as_deref(),
            Ok("028-launcher" | "039-syslog")
        )
}

pub fn is_launcher() -> bool {
    enabled() && std::env::var("AUTO_OS_SURFACE").as_deref() == Ok("028-launcher")
}

pub fn caps_launch_seq() -> bool {
    CAPS_LAUNCH_SEQ.load(Ordering::SeqCst)
}

pub fn stdin_closed() -> bool {
    STDIN_CLOSED.load(Ordering::SeqCst)
}

pub fn accept_surface_snapshot(line: &str) {
    if !enabled() {
        return;
    }
    if let Ok(body) = serde_json::from_str::<String>(line) {
        *SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(body);
    }
}

pub fn accept_surface_caps(line: &str) {
    if !enabled() {
        return;
    }
    let Some(rest) = line.strip_prefix("autoos.surface.caps\t") else {
        return;
    };
    for token in rest.split(['\t', ' ', ',']) {
        if token == "launch_seq=1" {
            CAPS_LAUNCH_SEQ.store(true, Ordering::SeqCst);
        }
    }
}

pub fn accept_surface_receipt(line: &str) {
    if !enabled() {
        return;
    }
    if let Some(payload) = line.strip_prefix("autoos.launch.result\t") {
        let mut queue = RECEIPTS.lock().unwrap_or_else(|e| e.into_inner());
        queue.push(payload.to_string());
    }
}

pub fn mark_stdin_closed() {
    STDIN_CLOSED.store(true, Ordering::SeqCst);
}

/// Start the inherited stdin reader thread once per process for native/A2R
/// binaries (AV `auto-ui-tool --internal-vm-exec-ace` runs its own stdin thread
/// and forwards lines directly to `accept_surface_*`).
pub fn ensure_stdin_reader() {
    if !enabled() {
        return;
    }
    STDIN_READER_STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("desktop-surface-stdin".into())
            .spawn(|| {
                use std::io::BufRead;
                let stdin = std::io::stdin();
                for line in stdin.lock().lines() {
                    let Ok(line) = line else {
                        break;
                    };
                    if line.starts_with('"') {
                        accept_surface_snapshot(&line);
                        continue;
                    }
                    if line.starts_with("autoos.surface.caps\t") {
                        accept_surface_caps(&line);
                        continue;
                    }
                    if line.starts_with("autoos.launch.result\t") {
                        accept_surface_receipt(&line);
                        continue;
                    }
                    let trimmed = line.trim();
                    if trimmed == "q" || trimmed == "quit" || trimmed == "exit" {
                        #[cfg(feature = "ui-iced")]
                        crate::ui::iced::renderer::request_host_exit();
                        mark_stdin_closed();
                        break;
                    }
                }
                mark_stdin_closed();
            });
    });
}

/// Format an inbound `<id>\t<status>\t<detail>[\t<seq>]` payload into the
/// launcher's `LaunchResult` argument grammar (`id|status|detail[|seq]`).
/// When the host advertised `launch_seq=1`, a receipt lacking a 4th sequence
/// field is marked with `|0` so `LaunchResult` rejects it instead of matching
/// an active request by ID alone.
pub fn format_receipt_arg(raw_tab_payload: &str, require_seq: bool) -> String {
    let mut parts: Vec<String> = raw_tab_payload
        .split('\t')
        .map(|s| s.replace('|', " "))
        .collect();
    if require_seq && parts.len() < 4 {
        while parts.len() < 3 {
            parts.push(String::new());
        }
        parts.push("0".to_string());
    }
    parts.join("|")
}

/// Format an uplink `autoos.launch` line for a validated app `id` and `seq`.
pub fn format_launch_line(id: &str, seq: i32, with_seq: bool) -> Option<String> {
    if id.is_empty() || id.contains(char::is_control) {
        return None;
    }
    if with_seq && seq > 0 {
        Some(format!("autoos.launch\t{id}\t{seq}"))
    } else {
        Some(format!("autoos.launch\t{id}"))
    }
}

#[derive(Debug)]
pub struct DesktopSurfaceClient {
    launcher: bool,
    sent: i32,
}

impl DesktopSurfaceClient {
    pub fn connect() -> Option<Self> {
        enabled().then(|| Self {
            launcher: std::env::var("AUTO_OS_SURFACE").as_deref() == Ok("028-launcher"),
            sent: 0,
        })
    }

    pub fn is_launcher(&self) -> bool {
        self.launcher
    }

    pub fn receive(&self) -> Option<String> {
        SNAPSHOT.try_lock().ok()?.take()
    }

    /// Raw `<id>\t<status>\t<detail>[\t<seq>]` payload, launcher only.
    pub fn receive_receipt_raw(&self) -> Option<String> {
        if !self.launcher {
            return None;
        }
        let mut queue = RECEIPTS.try_lock().ok()?;
        if queue.is_empty() {
            return None;
        }
        Some(queue.remove(0))
    }

    /// Formatted `LaunchResult` argument (`id|status|detail[|seq]`), launcher only.
    pub fn receive_receipt(&self) -> Option<String> {
        let raw = self.receive_receipt_raw()?;
        Some(format_receipt_arg(&raw, caps_launch_seq()))
    }

    pub fn publish_cmd(&mut self, seq: i32, cmd: &str) {
        if !self.launcher || seq == self.sent {
            return;
        }
        let Some(id) = cmd.strip_prefix("launch\t") else {
            return;
        };
        let Some(line) = format_launch_line(id, seq, caps_launch_seq()) else {
            return;
        };
        let mut stdout = std::io::stdout().lock();
        if writeln!(stdout, "{line}").and_then(|_| stdout.flush()).is_ok() {
            self.sent = seq;
        }
    }

    pub fn publish_from_snapshot(&mut self, states: &HashMap<String, auto_val::Value>) {
        if !self.launcher {
            return;
        }
        let seq = match states.get("launch_seq") {
            Some(auto_val::Value::Int(n)) => *n,
            Some(auto_val::Value::Uint(n)) => *n as i32,
            _ => return,
        };
        let Some(auto_val::Value::Str(cmd)) = states.get("__desktop_cmd") else {
            return;
        };
        self.publish_cmd(seq, cmd.as_str());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_line_formats_legacy_and_sequenced() {
        assert_eq!(
            format_launch_line("auto-term", 3, false).as_deref(),
            Some("autoos.launch\tauto-term")
        );
        assert_eq!(
            format_launch_line("auto-term", 3, true).as_deref(),
            Some("autoos.launch\tauto-term\t3")
        );
        assert_eq!(format_launch_line("", 1, true), None);
        assert_eq!(format_launch_line("bad\tid", 1, true), None);
        assert_eq!(format_launch_line("bad\nid", 1, false), None);
    }

    #[test]
    fn receipt_arg_preserves_legacy_and_guards_sequenced_mode() {
        assert_eq!(
            format_receipt_arg("notes\tok\tpid 12", false),
            "notes|ok|pid 12"
        );
        assert_eq!(
            format_receipt_arg("notes\tok\tpid 12\t4", true),
            "notes|ok|pid 12|4"
        );
        // When launch_seq=1 was negotiated, an unsequenced receipt gets seq=0
        // so Launcher rejects it as stale/uncorrelated.
        assert_eq!(
            format_receipt_arg("notes\tok\tpid 12", true),
            "notes|ok|pid 12|0"
        );
    }
}
