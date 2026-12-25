//! Shared stdio LSP client, UTF-16 position oracle, and preparation helpers
//! for explicit M4/M5 AACE diagnostics acceptance tests (`m4_aace_diagnostics`
//! and `m5_aace_component_diagnostics`).

#![cfg(unix)]
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::time::timeout;

pub const READ_TIMEOUT: Duration = Duration::from_secs(8);

static WORKSPACE_SEQ: AtomicU64 = AtomicU64::new(0);

pub struct Prepared {
    pub tool: PathBuf,
    pub frontend: PathBuf,
    pub identity: String,
    pub config_key: String,
}

pub fn prepared_or_skip(default_config: &str) -> Option<Prepared> {
    if std::env::var("M4_AACE_LSP").ok().as_deref() != Some("1") {
        eprintln!("SKIP: M4_AACE_LSP is not set to 1; real AACE LSP acceptance is not enabled");
        return None;
    }
    let tool = std::env::var_os("M4PC_TOOL")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            panic!(
                "PREPARATION MISSING: M4PC_TOOL is unset; run `cargo build --offline -p \
                 ace-aac-syntax-conformance --example m4-project-check`"
            )
        });
    let frontend = std::env::var_os("M4PC_FRONTEND")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            panic!(
                "PREPARATION MISSING: M4PC_FRONTEND is unset; run `m4-project-check prepare \
                 --out <new-directory>`"
            )
        });
    let identity = std::env::var("M4PC_IDENTITY").unwrap_or_else(|_| {
        panic!(
            "PREPARATION MISSING: M4PC_IDENTITY is unset; pass the externally recorded identity \
             printed by `m4-project-check prepare`"
        )
    });
    let config_key = std::env::var("M4PC_CONFIG").unwrap_or_else(|_| default_config.to_string());
    assert!(
        tool.is_absolute() && tool.is_file(),
        "PREPARATION MISSING: M4PC_TOOL must be an absolute file, got {}",
        tool.display()
    );
    assert!(
        frontend.is_absolute() && frontend.is_dir(),
        "PREPARATION MISSING: M4PC_FRONTEND must be an absolute directory, got {}",
        frontend.display()
    );
    let actual = std::fs::read_to_string(frontend.join("IDENTITY"))
        .unwrap_or_else(|err| panic!("PREPARATION MISSING: frontend IDENTITY: {err}"))
        .trim()
        .to_string();
    assert_eq!(
        actual, identity,
        "PREPARATION STALE: recorded identity differs from frontend IDENTITY"
    );
    for name in ["MANIFEST", "units.bin"] {
        assert!(
            frontend.join(name).is_file(),
            "PREPARATION MISSING: {} is absent",
            frontend.join(name).display()
        );
    }
    Some(Prepared {
        tool,
        frontend,
        identity,
        config_key,
    })
}

/// A temp workspace whose root directory is literally `ws` (the package id).
pub struct TempWorkspace {
    pub group: PathBuf,
    root: PathBuf,
}

impl TempWorkspace {
    pub fn new(prefix: &str) -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = WORKSPACE_SEQ.fetch_add(1, Ordering::Relaxed);
        let group =
            std::env::temp_dir().join(format!("{prefix}-{}-{stamp}-{seq}", std::process::id()));
        let root = group.join("ws");
        std::fs::create_dir_all(&root).expect("create temporary workspace");
        TempWorkspace { group, root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn snap_base(&self) -> PathBuf {
        self.group.join("snaps")
    }

    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.root.join(name);
        std::fs::write(&path, text).expect("write workspace source");
        path
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.group);
    }
}

pub fn file_uri(path: &Path) -> String {
    url::Url::from_file_path(path)
        .unwrap_or_else(|_| panic!("{} is not a file URI", path.display()))
        .to_string()
}

pub struct LspCli {
    pub child: Child,
    stdin: tokio::process::ChildStdin,
    stdout: tokio::process::ChildStdout,
    buffer: Vec<u8>,
    pub next_id: i64,
    pub seen: Vec<Value>,
}

impl LspCli {
    pub fn spawn(mut command: Command) -> Result<Self, String> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| format!("spawn auto-lsp failed: {err}"))?;
        let stdin = child.stdin.take().ok_or("server stdin not piped")?;
        let stdout = child.stdout.take().ok_or("server stdout not piped")?;
        Ok(LspCli {
            child,
            stdin,
            stdout,
            buffer: Vec::new(),
            next_id: 0,
            seen: Vec::new(),
        })
    }

    pub async fn send(&mut self, message: &Value) -> Result<(), String> {
        let body = serde_json::to_string(message).map_err(|err| err.to_string())?;
        self.stdin
            .write_all(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes())
            .await
            .map_err(|err| format!("write to server failed: {err}"))
    }

    pub async fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await?;
        self.wait_for_response(id).await
    }

    pub async fn notify(&mut self, method: &str, params: Value) -> Result<(), String> {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
            .await
    }

    pub async fn next_frame(&mut self, wait: Duration) -> Result<Option<Value>, String> {
        loop {
            if let Some(message) = take_message(&mut self.buffer)? {
                return Ok(Some(message));
            }
            let mut chunk = [0u8; 8192];
            match timeout(wait, self.stdout.read(&mut chunk)).await {
                Err(_) => return Ok(None),
                Ok(Err(err)) => return Err(format!("read from server failed: {err}")),
                Ok(Ok(0)) => return Err("server closed the connection".to_string()),
                Ok(Ok(n)) => self.buffer.extend_from_slice(&chunk[..n]),
            }
        }
    }

    pub async fn wait_for_response(&mut self, id: i64) -> Result<Value, String> {
        let deadline = Instant::now() + READ_TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(format!("timed out waiting for response {id}"));
            }
            let message = self
                .next_frame(remaining)
                .await?
                .ok_or_else(|| format!("timed out waiting for response {id}"))?;
            if message.get("id").and_then(Value::as_i64) == Some(id) {
                return Ok(message);
            }
            self.seen.push(message);
        }
    }

    pub async fn initialize(&mut self, root_uri: Option<String>) -> Result<(), String> {
        let init = self
            .request(
                "initialize",
                json!({
                    "processId": null,
                    "rootUri": root_uri,
                    "capabilities": {},
                }),
            )
            .await?;
        if !init["result"]["capabilities"].is_object() {
            return Err(format!("initialize did not return capabilities: {init}"));
        }
        self.notify("initialized", json!({})).await
    }

    pub fn publishes_since(&self, uri: &str, from: usize) -> Vec<&Value> {
        self.seen[from..]
            .iter()
            .filter(|message| {
                message.get("method").and_then(Value::as_str)
                    == Some("textDocument/publishDiagnostics")
                    && message["params"]["uri"].as_str() == Some(uri)
            })
            .collect()
    }

    pub fn any_publish_since(&self, from: usize) -> bool {
        self.seen[from..].iter().any(|message| {
            message.get("method").and_then(Value::as_str) == Some("textDocument/publishDiagnostics")
        })
    }

    pub async fn wait_for_publishes(
        &mut self,
        mark: usize,
        expected: &[(&str, i64)],
        wait: Duration,
    ) -> Result<(), String> {
        let deadline = Instant::now() + wait;
        loop {
            if has_publishes(&self.seen[mark..], expected) {
                return Ok(());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(format!(
                    "timed out waiting for publishes {expected:?}; seen: {:#?}",
                    &self.seen[mark..]
                ));
            }
            match self.next_frame(remaining).await? {
                Some(message) => self.seen.push(message),
                None => {
                    return Err(format!(
                        "timed out waiting for publishes {expected:?}; seen: {:#?}",
                        &self.seen[mark..]
                    ))
                }
            }
        }
    }

    pub async fn wait_for_show_message(
        &mut self,
        mark: usize,
        needle: &str,
        wait: Duration,
    ) -> Result<Value, String> {
        let deadline = Instant::now() + wait;
        loop {
            if let Some(message) = self.seen[mark..].iter().find(|message| {
                is_show_message(message) && show_message_text(message).contains(needle)
            }) {
                return Ok(message.clone());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(format!(
                    "timed out waiting for showMessage `{needle}`; seen: {:#?}",
                    &self.seen[mark..]
                ));
            }
            match self.next_frame(remaining).await? {
                Some(message) => self.seen.push(message),
                None => {
                    return Err(format!(
                        "timed out waiting for showMessage `{needle}`; seen: {:#?}",
                        &self.seen[mark..]
                    ))
                }
            }
        }
    }

    pub async fn settle(&mut self, quiet: Duration) -> Result<(), String> {
        loop {
            match self.next_frame(quiet).await? {
                Some(message) => self.seen.push(message),
                None => return Ok(()),
            }
        }
    }

    pub async fn shutdown(&mut self) -> Result<(), String> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": "shutdown", "params": null}))
            .await?;
        let response = self.wait_for_response(id).await?;
        if response.get("result").is_none() {
            return Err(format!("shutdown response: {response}"));
        }
        self.notify("exit", json!({})).await?;
        let status = timeout(READ_TIMEOUT, self.child.wait())
            .await
            .map_err(|_| "server did not exit promptly".to_string())?
            .map_err(|err| format!("wait server: {err}"))?;
        if status.code() != Some(0) {
            return Err(format!("server exited with {status:?}"));
        }
        Ok(())
    }
}

impl Drop for LspCli {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

fn take_message(buffer: &mut Vec<u8>) -> Result<Option<Value>, String> {
    let Some(header_end) = buffer.windows(4).position(|window| window == b"\r\n\r\n") else {
        return Ok(None);
    };
    let header = String::from_utf8_lossy(&buffer[..header_end]).into_owned();
    let mut length = None;
    for line in header.split("\r\n") {
        if let Some(value) = line.strip_prefix("Content-Length:") {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let Some(length) = length else {
        return Err(format!("frame without Content-Length: {header:?}"));
    };
    let body_start = header_end + 4;
    if buffer.len() < body_start + length {
        return Ok(None);
    }
    let body = buffer[body_start..body_start + length].to_vec();
    buffer.drain(..body_start + length);
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|err| format!("malformed frame body: {err}"))
}

fn has_publishes(messages: &[Value], expected: &[(&str, i64)]) -> bool {
    expected.iter().all(|(uri, version)| {
        messages.iter().any(|message| {
            message.get("method").and_then(Value::as_str) == Some("textDocument/publishDiagnostics")
                && message["params"]["uri"].as_str() == Some(*uri)
                && message["params"]["version"].as_i64() == Some(*version)
        })
    })
}

pub fn is_show_message(message: &Value) -> bool {
    message.get("method").and_then(Value::as_str) == Some("window/showMessage")
}

pub fn show_message_text(message: &Value) -> &str {
    message["params"]["message"].as_str().unwrap_or_default()
}

pub fn diagnostics_of(publish: &Value) -> &Vec<Value> {
    publish["params"]["diagnostics"]
        .as_array()
        .unwrap_or_else(|| panic!("publishDiagnostics without diagnostics: {publish}"))
}

pub fn version_of(publish: &Value) -> Option<i64> {
    publish["params"]["version"].as_i64()
}

fn line_start(text: &str, line: u64) -> usize {
    if line == 0 {
        return 0;
    }
    let mut current = 0u64;
    for (index, ch) in text.char_indices() {
        if ch == '\n' {
            current += 1;
            if current == line {
                return index + 1;
            }
        }
    }
    text.len()
}

fn line_text(text: &str, line: u64) -> &str {
    let start = line_start(text, line);
    let rest = &text[start..];
    match rest.find('\n') {
        Some(end) => &rest[..end],
        None => rest,
    }
}

fn utf16_col_to_byte(line: &str, character: u64) -> usize {
    let mut utf16 = 0u64;
    for (index, ch) in line.char_indices() {
        if utf16 >= character {
            return index;
        }
        utf16 += ch.len_utf16() as u64;
    }
    line.len()
}

pub fn range_slice(text: &str, range: &Value) -> String {
    let start_line = range["start"]["line"].as_u64().unwrap_or(0);
    let start_char = range["start"]["character"].as_u64().unwrap_or(0);
    let end_line = range["end"]["line"].as_u64().unwrap_or(0);
    let end_char = range["end"]["character"].as_u64().unwrap_or(0);
    let start =
        line_start(text, start_line) + utf16_col_to_byte(line_text(text, start_line), start_char);
    let end = line_start(text, end_line) + utf16_col_to_byte(line_text(text, end_line), end_char);
    assert!(
        start <= end && end <= text.len(),
        "range {range} outside document (start {start}, end {end}, len {})",
        text.len()
    );
    text.get(start..end).unwrap_or_default().to_string()
}

/// Independent UTF-16 position oracle.
pub fn position_oracle(text: &str, byte_offset: usize) -> (u64, u64) {
    let bytes = text.as_bytes();
    let mut line = 0u64;
    let mut character = 0u64;
    let mut i = 0usize;
    while i < byte_offset {
        if bytes[i] == b'\r' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' && i + 2 <= byte_offset {
                i += 2;
            } else {
                i += 1;
            }
            line += 1;
            character = 0;
        } else if bytes[i] == b'\n' {
            i += 1;
            line += 1;
            character = 0;
        } else {
            let ch = text[i..].chars().next().expect("valid UTF-8");
            i += ch.len_utf8();
            character += ch.len_utf16() as u64;
        }
    }
    (line, character)
}

pub fn open_params(uri: &str, version: i64, text: &str) -> Value {
    json!({
        "textDocument": {
            "uri": uri,
            "languageId": "auto",
            "version": version,
            "text": text,
        }
    })
}

pub fn change_params(uri: &str, version: i64, text: &str) -> Value {
    json!({
        "textDocument": { "uri": uri, "version": version },
        "contentChanges": [{ "text": text }],
    })
}

pub fn close_params(uri: &str) -> Value {
    json!({"textDocument": {"uri": uri}})
}

pub fn real_command(prepared: &Prepared, snap_base: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_auto-lsp"));
    command
        .env("AUTO_LSP_M4_PROJECT_CHECK_TOOL", &prepared.tool)
        .env("AUTO_LSP_M4_PROJECT_CHECK_FRONTEND", &prepared.frontend)
        .env("AUTO_LSP_M4_PROJECT_CHECK_IDENTITY", &prepared.identity)
        .env("AUTO_LSP_M4_PROJECT_CHECK_CONFIG", &prepared.config_key)
        .env("AUTO_LSP_M4_PROJECT_CHECK_SNAP_ROOT", snap_base);
    command
}

pub fn assert_snap_base_empty(base: &Path) {
    if !base.exists() {
        return;
    }
    let entries: Vec<_> = std::fs::read_dir(base)
        .expect("read snap base")
        .map(|entry| entry.expect("dir entry").file_name())
        .collect();
    assert!(
        entries.is_empty(),
        "private snapshot residue under {}: {entries:?}",
        base.display()
    );
}

pub fn assert_only_aace_sources(messages: &[Value]) {
    for message in messages {
        if message.get("method").and_then(Value::as_str) != Some("textDocument/publishDiagnostics")
        {
            continue;
        }
        for diagnostic in diagnostics_of(message) {
            assert_eq!(
                diagnostic["source"].as_str(),
                Some("aace"),
                "explicit M4/M5 diagnostics must be distinguishable from RACE: {diagnostic}"
            );
        }
    }
}
