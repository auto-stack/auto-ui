//! Scoped snapshot delivery to the two desktop utilities. Each child owns its
//! inherited pipes. A slow reader must never block the desktop event loop.
use crate::ui::{app_registry::AppRegistryEntry, syslog};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender},
    time::Instant,
};

pub(super) const LAUNCHER_ID: &str = "028-launcher";
const LAUNCHER: &str = LAUNCHER_ID;
const VIEWER: &str = "039-syslog";

pub(super) fn prepare(cmd: &mut Command, id: &str) {
    cmd.env_remove("AUTO_OS_SURFACE");
    if matches!(id, LAUNCHER | VIEWER) {
        cmd.env("AUTO_OS_SURFACE", id).stdin(Stdio::piped());
        if id == LAUNCHER {
            cmd.stdout(Stdio::piped());
        }
    }
}

/// Downstream traffic to one child's stdin. Snapshots travel as JSON strings so
/// the child's reader can tell them from protocol lines.
pub(super) enum Downstream {
    Snapshot(String),
    Line(String),
}

pub(super) enum Surface {
    Launcher {
        tx: SyncSender<Downstream>,
        rx: Receiver<String>,
    },
    Viewer {
        tx: SyncSender<String>,
        last: u64,
        at: Option<Instant>,
    },
}

/// LAUNCHER-005: the launcher's answer line to a launch intent. Tabs and
/// newlines never cross, so the child's line reader sees exactly one record.
pub(super) fn receipt_line(id: &str, status: &str, detail: &str) -> String {
    format!(
        "autoos.launch.result\t{}\t{status}\t{}",
        cell(id),
        cell(detail)
    )
}

fn cell(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn allowed(registry: &[AppRegistryEntry], id: &str) -> bool {
    registry.iter().any(|e| e.desktop_visible && e.id == id)
}

fn launch_id(line: &str) -> Option<&str> {
    let id = line.strip_prefix("autoos.launch\t")?;
    (!id.is_empty() && !id.contains(char::is_control)).then_some(id)
}

fn snapshot() -> String {
    syslog::snapshot()
        .iter()
        .map(|row| {
            let time = chrono::DateTime::from_timestamp_millis(row.ts_ms as i64)
                .map(|t| {
                    t.with_timezone(&chrono::Local)
                        .format("%H:%M:%S")
                        .to_string()
                })
                .unwrap_or_default();
            format!(
                "{}\t{time}\t{}\t{}\t{}",
                row.seq,
                row.level,
                cell(&row.source),
                cell(&row.msg)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl Surface {
    pub(super) fn attach(
        child: &mut Child,
        id: &str,
        registry: &[AppRegistryEntry],
    ) -> Option<Self> {
        if !matches!(id, LAUNCHER | VIEWER) {
            return None;
        }
        let mut input = child.stdin.take()?;
        let (tx, rx) = mpsc::sync_channel::<Downstream>(1);
        std::thread::spawn(move || {
            for body in rx {
                let line = match body {
                    Downstream::Snapshot(body) => serde_json::Value::String(body).to_string(),
                    Downstream::Line(line) => line,
                };
                if writeln!(input, "{line}").is_err() {
                    break;
                }
            }
        });
        if id == VIEWER {
            // The viewer only ever sends snapshots; adapt its plain channel.
            let (viewer_tx, viewer_rx) = mpsc::sync_channel::<String>(1);
            std::thread::spawn(move || {
                for body in viewer_rx {
                    if tx.send(Downstream::Snapshot(body)).is_err() {
                        break;
                    }
                }
            });
            return Some(Self::Viewer {
                tx: viewer_tx,
                last: 0,
                at: None,
            });
        }
        let output = child.stdout.take()?;
        let catalog = registry
            .iter()
            .filter(|e| e.desktop_visible)
            .map(|e| {
                let title = e.title_zh.as_ref().unwrap_or(&e.title);
                format!(
                    "{}\t{}\t{}\t{}",
                    cell(&e.id),
                    cell(title),
                    cell(&e.icon),
                    cell(&e.category)
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        tx.send(Downstream::Snapshot(catalog)).ok()?;
        let (commands, rx) = mpsc::sync_channel(8);
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Some(id) = launch_id(&line) {
                    if commands.send(id.to_owned()).is_err() {
                        break;
                    }
                }
            }
        });
        Some(Self::Launcher { tx, rx })
    }

    /// LAUNCHER-005: write a launch receipt to the launcher's stdin.
    /// `status` is `ok` (new process), `focus` (existing window raised) or `fail`.
    pub(super) fn receipt(&self, id: &str, status: &str, detail: &str) {
        let Self::Launcher { tx, .. } = self else {
            return;
        };
        let _ = tx.try_send(Downstream::Line(receipt_line(id, status, detail)));
    }

    pub(super) fn poll(&mut self, registry: &[AppRegistryEntry]) -> Option<String> {
        match self {
            Self::Launcher { rx, .. } => {
                let id = rx.try_recv().ok()?;
                if allowed(registry, &id) {
                    return Some(id);
                }
                syslog::push(
                    syslog::SyslogLevel::Warn,
                    "launcher",
                    "Unknown application".into(),
                );
                self.receipt(&id, "fail", "unknown application");
            }
            Self::Viewer { tx, last, at } => {
                let now = Instant::now();
                let seq = syslog::dirty_seq();
                if (at.is_none() || syslog::injection_due(seq, *last, *at, now))
                    && tx.try_send(snapshot()).is_ok()
                {
                    *last = seq;
                    *at = Some(now);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_commands_and_flat_rows() {
        assert_eq!(
            launch_id("autoos.launch\t011-calculator"),
            Some("011-calculator")
        );
        for bad in [
            "launch\tid",
            "autoos.launch\t",
            "autoos.launch\ta\tb",
            "open\tfile",
        ] {
            assert_eq!(launch_id(bad), None);
        }
        assert!(!allowed(&[], "011-calculator"));
        assert_eq!(cell("窗\t口\r\n"), "窗 口  ");
    }
}
