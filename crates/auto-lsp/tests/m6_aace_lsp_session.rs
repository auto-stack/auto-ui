//! PLAN-294 (M6 B6): real-process acceptance for explicit persistent `M5PS/1`
//! project-check sessions and diagnostic holds in `auto-lsp`.
//!
//! Real AACE session cases are explicitly enabled with `M6_AACE_UI=1`. Once
//! enabled, missing, stale, or mismatched preparation FAILS CLOSED with a
//! named panic (`PREPARATION MISSING` / `PREPARATION STALE`), NEVER silently
//! skips. When `M6_AACE_UI` is not set to `1`, real-tool cases print `SKIP`
//! and return so default product tests stay independent of development tools.
//!
//! Required preparation variables when `M6_AACE_UI=1`:
//! - `M5PS_TOOL`                 absolute path to built `m5-project-session`
//! - `M5PS_FRONTEND`             prepared `rules-v1` M5PS directory
//! - `M5PS_IDENTITY`             externally recorded 64-hex identity of `M5PS_FRONTEND`
//! - `M5PS_COMPONENT_FRONTEND`   prepared `rules-age-component-v1` M5PS directory
//! - `M5PS_COMPONENT_IDENTITY`   externally recorded 64-hex identity of `M5PS_COMPONENT_FRONTEND`
//! - `M4PC_TOOL`                 absolute path to built `m4-project-check` (V-01 single-check oracle)
//! - `M4PC_FRONTEND` or `ORD_DIR`   prepared `rules-v1` M4PC directory
//! - `M4PC_IDENTITY` or `ORD_ID`    externally recorded 64-hex identity of ordinary M4PC directory
//! - `M4PC_COMPONENT_FRONTEND` or `COMP_DIR`  prepared `rules-age-component-v1` M4PC directory
//! - `M4PC_COMPONENT_IDENTITY` or `COMP_ID`   externally recorded 64-hex identity of component M4PC directory

#![cfg(unix)]

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use auto_host_runtime::service_diagnostic::{
    byte_span_to_utf16_range, ByteSpan, PublishIntent, ServiceTerminalKind,
};
use auto_host_runtime::service_session::{
    CheckOutcome, M4pcClient, PreparedM4pcFrontend, PreparedM5psFrontend, ReleaseOutcome,
    ServiceSessionClient, ServiceSessionConfig, SessionProjectSnapshot, SessionSourceFile,
    CONFIG_COMPONENT, CONFIG_ORDINARY,
};
use auto_lsp::diagnostics::DocumentSnapshot;
use auto_lsp::m5_session::{
    admit_m5_publication, snapshot_from_documents, ConnectionKey, M5Admission, M5Config,
    M5SessionManager, ServiceHealth, DEFAULT_CHECK_TIMEOUT,
};
use serde_json::{json, Value};
use support::{
    assert_only_aace_sources, assert_snap_base_empty, change_params, close_params, diagnostics_of,
    file_uri, open_params, position_oracle, range_slice, version_of, LspCli, TempWorkspace,
};
use tokio::process::Command;

const PUBLISH_WAIT: Duration = Duration::from_secs(12);
const SHOW_WAIT: Duration = Duration::from_secs(6);

const MAIN_GOOD: &str = "use ws.util.hello\nfn main() int { return hello() }\n";
const MAIN_BAD_CALL: &str = "use ws.util.hello\nfn main() int { return hello2() }\n";
const UTIL_GOOD: &str = "pub fn hello() int { return 1 }\n";
const UTIL_BAD: &str = "pub fn hello() int { return nosuch }\n";
const UTIL_CJK_CRLF: &str = "// 中文 😀\r\npub fn hello() int { return nosuch }\r\n";
const FSTR_BAD: &str = "fn main() int { let s = f\"abc ${1 + 2\" }";

const COMP_SELECTDAY_GOOD: &str = "\
node C {
  msg M { SelectDay(str, int) }
  model { s str = \"\"; d int = 0 }
  view { button \"b\" { onclick: .SelectDay(.s, .d) } }
  on { .SelectDay(a, b) -> {} }
}
";

const COMP_SELECTDAY_BAD: &str = "\
node C {
  msg M { SelectDay(str, int) }
  model { s str = \"\"; d int = 0 }
  view { button \"b\" { onclick: .SelectDay(.d, .s) } }
  on { .SelectDay(a, b) -> {} }
}
";

struct PreparedM6 {
    m5ps_tool: PathBuf,
    m5ps_ord: PreparedM5psFrontend,
    m5ps_comp: PreparedM5psFrontend,
    m4pc_tool: PathBuf,
    m4pc_ord: PreparedM4pcFrontend,
    m4pc_comp: PreparedM4pcFrontend,
}

fn require_env(primary: &str, fallback: Option<&str>) -> String {
    if let Ok(v) = std::env::var(primary) {
        if !v.is_empty() {
            return v;
        }
    }
    if let Some(fb) = fallback {
        if let Ok(v) = std::env::var(fb) {
            if !v.is_empty() {
                return v;
            }
        }
    }
    match fallback {
        Some(fb) => panic!("PREPARATION MISSING: neither {primary} nor {fb} is set"),
        None => panic!("PREPARATION MISSING: {primary} is unset"),
    }
}

fn prepared_m6_or_skip() -> Option<PreparedM6> {
    if std::env::var("M6_AACE_UI").ok().as_deref() != Some("1") {
        eprintln!("SKIP: M6_AACE_UI is not set to 1; real M6 AACE LSP session tests are disabled");
        return None;
    }

    let m5ps_tool = PathBuf::from(require_env("M5PS_TOOL", None));
    assert!(
        m5ps_tool.is_absolute() && m5ps_tool.is_file(),
        "PREPARATION MISSING: M5PS_TOOL must be an absolute file, got {}",
        m5ps_tool.display()
    );
    let m5ps_ord_dir = PathBuf::from(require_env("M5PS_FRONTEND", None));
    let m5ps_ord_id = require_env("M5PS_IDENTITY", None);
    let m5ps_ord = PreparedM5psFrontend::load(&m5ps_ord_dir, CONFIG_ORDINARY)
        .unwrap_or_else(|e| panic!("PREPARATION STALE: M5PS_FRONTEND: {e}"));
    assert_eq!(
        m5ps_ord.identity, m5ps_ord_id,
        "PREPARATION STALE: M5PS_IDENTITY does not match M5PS_FRONTEND/IDENTITY"
    );

    let m5ps_comp_dir = PathBuf::from(require_env("M5PS_COMPONENT_FRONTEND", None));
    let m5ps_comp_id = require_env("M5PS_COMPONENT_IDENTITY", None);
    let m5ps_comp = PreparedM5psFrontend::load(&m5ps_comp_dir, CONFIG_COMPONENT)
        .unwrap_or_else(|e| panic!("PREPARATION STALE: M5PS_COMPONENT_FRONTEND: {e}"));
    assert_eq!(
        m5ps_comp.identity, m5ps_comp_id,
        "PREPARATION STALE: M5PS_COMPONENT_IDENTITY does not match M5PS_COMPONENT_FRONTEND/IDENTITY"
    );

    let m4pc_tool = PathBuf::from(require_env("M4PC_TOOL", None));
    assert!(
        m4pc_tool.is_absolute() && m4pc_tool.is_file(),
        "PREPARATION MISSING: M4PC_TOOL must be an absolute file, got {}",
        m4pc_tool.display()
    );
    let m4pc_ord_dir = PathBuf::from(require_env("M4PC_FRONTEND", Some("ORD_DIR")));
    let m4pc_ord_id = require_env("M4PC_IDENTITY", Some("ORD_ID"));
    let m4pc_ord = PreparedM4pcFrontend::load(&m4pc_ord_dir, CONFIG_ORDINARY)
        .unwrap_or_else(|e| panic!("PREPARATION STALE: M4PC ordinary frontend: {e}"));
    assert_eq!(
        m4pc_ord.identity, m4pc_ord_id,
        "PREPARATION STALE: ordinary M4PC identity mismatch"
    );

    let m4pc_comp_dir = PathBuf::from(require_env("M4PC_COMPONENT_FRONTEND", Some("COMP_DIR")));
    let m4pc_comp_id = require_env("M4PC_COMPONENT_IDENTITY", Some("COMP_ID"));
    let m4pc_comp = PreparedM4pcFrontend::load(&m4pc_comp_dir, CONFIG_COMPONENT)
        .unwrap_or_else(|e| panic!("PREPARATION STALE: M4PC component frontend: {e}"));
    assert_eq!(
        m4pc_comp.identity, m4pc_comp_id,
        "PREPARATION STALE: component M4PC identity mismatch"
    );

    Some(PreparedM6 {
        m5ps_tool,
        m5ps_ord,
        m5ps_comp,
        m4pc_tool,
        m4pc_ord,
        m4pc_comp,
    })
}

fn clear_aace_env(cmd: &mut Command) {
    for name in [
        "AUTO_LSP_M4_PROJECT_CHECK_TOOL",
        "AUTO_LSP_M4_PROJECT_CHECK_FRONTEND",
        "AUTO_LSP_M4_PROJECT_CHECK_IDENTITY",
        "AUTO_LSP_M4_PROJECT_CHECK_CONFIG",
        "AUTO_LSP_M4_PROJECT_CHECK_SNAP_ROOT",
        "AUTO_LSP_M4_PROJECT_CHECK_TIMEOUT_MS",
        "AUTO_LSP_M5_PROJECT_SESSION_TOOL",
        "AUTO_LSP_M5_PROJECT_SESSION_FRONTEND",
        "AUTO_LSP_M5_PROJECT_SESSION_IDENTITY",
        "AUTO_LSP_M5_PROJECT_SESSION_CONFIG",
        "AUTO_LSP_M5_PROJECT_SESSION_SNAP_ROOT",
        "AUTO_LSP_M5_PROJECT_SESSION_TIMEOUT_MS",
    ] {
        cmd.env_remove(name);
    }
}

fn m5_command(tool: &Path, fe: &PreparedM5psFrontend, snap_base: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_auto-lsp"));
    clear_aace_env(&mut cmd);
    cmd.env("AUTO_LSP_M5_PROJECT_SESSION_TOOL", tool)
        .env("AUTO_LSP_M5_PROJECT_SESSION_FRONTEND", &fe.dir)
        .env("AUTO_LSP_M5_PROJECT_SESSION_IDENTITY", &fe.identity)
        .env("AUTO_LSP_M5_PROJECT_SESSION_CONFIG", &fe.config)
        .env("AUTO_LSP_M5_PROJECT_SESSION_SNAP_ROOT", snap_base);
    cmd
}

fn flipped_hex64(id: &str) -> String {
    let mut b = id.as_bytes().to_vec();
    b[63] = if b[63] == b'0' { b'1' } else { b'0' };
    String::from_utf8(b).unwrap()
}

fn descendant_pids(root_pid: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut stack = vec![root_pid];
    while let Some(pid) = stack.pop() {
        let task_dir = format!("/proc/{pid}/task");
        let Ok(entries) = std::fs::read_dir(&task_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let children_path = entry.path().join("children");
            if let Ok(raw) = std::fs::read_to_string(&children_path) {
                for tok in raw.split_whitespace() {
                    if let Ok(cpid) = tok.parse::<u32>() {
                        if !out.contains(&cpid) {
                            out.push(cpid);
                            stack.push(cpid);
                        }
                    }
                }
            }
        }
    }
    out
}

fn pid_alive(pid: u32) -> bool {
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    unsafe { kill(pid as i32, 0) == 0 }
}

fn pid_is_zombie(pid: u32) -> bool {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    // Format: "<pid> (<comm>) <state> ..."
    let Some(after_comm) = stat.rsplit_once(") ") else {
        return false;
    };
    after_comm.1.starts_with('Z')
}

fn wait_pid_dead(pid: u32, max_wait: Duration) -> bool {
    let deadline = Instant::now() + max_wait;
    while Instant::now() < deadline {
        if !pid_alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    !pid_alive(pid)
}

fn wait_pid_terminated_or_zombie(pid: u32, max_wait: Duration) -> bool {
    let deadline = Instant::now() + max_wait;
    while Instant::now() < deadline {
        if !pid_alive(pid) || pid_is_zombie(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    !pid_alive(pid) || pid_is_zombie(pid)
}

async fn shutdown_and_drain(cli: &mut LspCli) -> Result<(), String> {
    let response = cli.request("shutdown", Value::Null).await?;
    if response.get("result").is_none() {
        return Err(format!("shutdown response: {response}"));
    }
    // Drain any logMessage notifications flushed concurrently with the shutdown response.
    cli.settle(Duration::from_millis(80)).await?;
    cli.notify("exit", json!({})).await?;
    let status = tokio::time::timeout(Duration::from_secs(8), cli.child.wait())
        .await
        .map_err(|_| "server did not exit promptly".to_string())?
        .map_err(|err| format!("wait server: {err}"))?;
    if status.code() != Some(0) {
        return Err(format!("server exited with {status:?}"));
    }
    Ok(())
}

fn pid_cmdline(pid: u32) -> String {
    std::fs::read(format!("/proc/{pid}/cmdline"))
        .map(|b| {
            b.split(|&x| x == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default()
}

fn find_service_pids(lsp_pid: u32) -> Vec<u32> {
    descendant_pids(lsp_pid)
        .into_iter()
        .filter(|&pid| {
            let cmd = pid_cmdline(pid);
            cmd.contains("m5-project-session") || cmd.contains("relay-m5ps")
        })
        .collect()
}

fn extract_log_messages(seen: &[Value], from: usize) -> Vec<String> {
    seen[from..]
        .iter()
        .filter(|m| m.get("method").and_then(Value::as_str) == Some("window/logMessage"))
        .filter_map(|m| m["params"]["message"].as_str().map(str::to_string))
        .collect()
}

fn parse_kv_i64(line: &str, key: &str) -> Option<i64> {
    let prefix = format!("{key}=");
    line.split_whitespace()
        .find_map(|tok| tok.strip_prefix(&prefix))
        .and_then(|v| v.parse::<i64>().ok())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AppliedWitness {
    conn_gen: i64,
    session_token: i64,
    seq: i64,
    executed: i64,
    raw: String,
}

fn applied_witnesses(seen: &[Value], from: usize) -> Vec<AppliedWitness> {
    extract_log_messages(seen, from)
        .into_iter()
        .filter(|msg| msg.starts_with("m5-project-session: applied "))
        .filter_map(|msg| {
            Some(AppliedWitness {
                conn_gen: parse_kv_i64(&msg, "conn_gen")?,
                session_token: parse_kv_i64(&msg, "session_token")?,
                seq: parse_kv_i64(&msg, "seq")?,
                executed: parse_kv_i64(&msg, "executed")?,
                raw: msg,
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NormalizedDiag {
    file: String,
    code: String,
    range: (u64, u64, u64, u64),
    slice: String,
}

fn oracle_m4pc_diagnostics(
    tool: &Path,
    frontend: &PreparedM4pcFrontend,
    snap_root: &Path,
    entry: &str,
    files: &[(&str, i64, i64, &str)],
) -> Vec<NormalizedDiag> {
    std::fs::create_dir_all(snap_root).expect("create oracle snap_root");
    let snap = SessionProjectSnapshot::new(
        "oracle-req",
        "ws",
        entry,
        &frontend.config,
        files
            .iter()
            .map(|(n, v, e, s)| SessionSourceFile::new(*n, *v, *e, *s))
            .collect(),
    );
    let reply = M4pcClient::check_once(tool, frontend, snap_root, &snap, Duration::from_secs(15))
        .expect("M4PC oracle check_once");
    assert_eq!(reply.frame_status, "ok", "oracle frame_status: {reply:?}");
    let proj = reply.projection.expect("oracle projection");
    let mut out = Vec::new();
    for d in proj.located {
        let text = files
            .iter()
            .find(|(n, _, _, _)| *n == d.file)
            .map(|(_, _, _, s)| *s)
            .expect("oracle file text");
        let utf16 = byte_span_to_utf16_range(
            text,
            ByteSpan {
                start: d.start as u64,
                end: d.end as u64,
            },
        )
        .expect("oracle utf16");
        out.push(NormalizedDiag {
            file: d.file,
            code: d.code,
            range: (
                utf16.start.line as u64,
                utf16.start.col as u64,
                utf16.end.line as u64,
                utf16.end.col as u64,
            ),
            slice: d.slice,
        });
    }
    out
}

fn normalize_lsp_publish(file: &str, text: &str, publish: &Value) -> Vec<NormalizedDiag> {
    diagnostics_of(publish)
        .iter()
        .map(|d| {
            let r = &d["range"];
            let range = (
                r["start"]["line"].as_u64().unwrap(),
                r["start"]["character"].as_u64().unwrap(),
                r["end"]["line"].as_u64().unwrap(),
                r["end"]["character"].as_u64().unwrap(),
            );
            NormalizedDiag {
                file: file.to_string(),
                code: d["code"].as_str().unwrap_or_default().to_string(),
                range,
                slice: range_slice(text, r),
            }
        })
        .collect()
}

/// Write a tiny Python3 M5PS/1 relay wrapping the REAL `m5-project-session`.
/// When `flag` does not exist, it transparently relays every frame to the real
/// persistent child. When `flag` contains:
///   - `corrupt-header`: sends malformed header and exits
///   - `corrupt-digest`: relays request to real child, flips one payload byte
///     (breaking BLAKE3), sends corrupted frame and exits
///   - `hang`: spawns a grandchild `sleep 30` (recording its PID to `gc_pid`)
///     and blocks without writing a reply, exercising timeout + process-tree reap.
fn write_relay_wrapper(real_tool: &Path, flag: &Path, gc_pid: &Path, path: &Path) {
    let script = format!(
        r#"#!/usr/bin/env python3
import os, subprocess, sys, time

REAL = {real:?}
FLAG = {flag:?}
GC_PID = {gc_pid:?}

proc = subprocess.Popen(
    [REAL] + sys.argv[1:],
    stdin=subprocess.PIPE,
    stdout=subprocess.PIPE,
)

def read_exact(stream, n):
    buf = bytearray()
    while len(buf) < n:
        chunk = stream.read(n - len(buf))
        if not chunk:
            return None
        buf.extend(chunk)
    return bytes(buf)

try:
    while True:
        hdr = sys.stdin.buffer.readline()
        if not hdr:
            break
        parts = hdr.decode("utf-8").strip().split(" ")
        body_len = int(parts[2])
        body = read_exact(sys.stdin.buffer, body_len)
        if body is None:
            break

        mode = None
        if os.path.exists(FLAG):
            with open(FLAG, "r", encoding="utf-8") as f:
                mode = f.read().strip()

        if mode == "corrupt-header":
            sys.stdout.buffer.write(b"M5PS/2 ok ok 0 " + b"0" * 64 + b"\n")
            sys.stdout.buffer.flush()
            break
        if mode == "hang":
            gc = subprocess.Popen(["sleep", "30"])
            with open(GC_PID, "w", encoding="utf-8") as f:
                f.write(str(gc.pid))
            time.sleep(30)
            break

        proc.stdin.write(hdr)
        proc.stdin.write(body)
        proc.stdin.flush()

        rhdr = proc.stdout.readline()
        if not rhdr:
            break
        rparts = rhdr.decode("utf-8").strip().split(" ")
        rlen = int(rparts[3])
        rbody = read_exact(proc.stdout, rlen)
        rtrail = proc.stdout.readline()
        if rbody is None or not rtrail:
            break

        if mode == "corrupt-digest" and len(rbody) > 0:
            corrupted = bytearray(rbody)
            corrupted[0] ^= 0x01
            sys.stdout.buffer.write(rhdr)
            sys.stdout.buffer.write(bytes(corrupted))
            sys.stdout.buffer.write(rtrail)
            sys.stdout.buffer.flush()
            break

        sys.stdout.buffer.write(rhdr)
        sys.stdout.buffer.write(rbody)
        sys.stdout.buffer.write(rtrail)
        sys.stdout.buffer.flush()
finally:
    try:
        proc.stdin.close()
    except Exception:
        pass
    try:
        proc.wait(timeout=2)
    except Exception:
        proc.kill()
"#,
        real = real_tool.to_str().unwrap(),
        flag = flag.to_str().unwrap(),
        gc_pid = gc_pid.to_str().unwrap(),
    );
    std::fs::write(path, script).expect("write relay wrapper");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .expect("chmod relay wrapper");
}

fn copy_m5_frontend(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).expect("create copied m5 frontend dir");
    for name in ["MANIFEST", "IDENTITY", "session-driver"] {
        std::fs::copy(src.join(name), dst.join(name))
            .unwrap_or_else(|e| panic!("copy {name}: {e}"));
    }
}

// ---------------------------------------------------------------------------
// V-01 / AC-01: Ordinary 2-file continuous editing + UTF-16 + M4PC oracle parity
// ---------------------------------------------------------------------------

#[tokio::test]
async fn v01_ordinary_two_file_continuous_edits_utf16_and_m4pc_parity() {
    let started = Instant::now();
    let Some(prep) = prepared_m6_or_skip() else {
        return;
    };

    let ws = TempWorkspace::new("ui-294-v01-ord");
    let main_path = ws.write("main.at", MAIN_GOOD);
    let util_path = ws.write("util.at", UTIL_GOOD);
    let main_uri = file_uri(&main_path);
    let util_uri = file_uri(&util_path);
    let root_uri = file_uri(ws.root());
    let snap_base = ws.snap_base();
    let oracle_snap = ws.group.join("oracle-snaps");

    let mut cli = LspCli::spawn(m5_command(&prep.m5ps_tool, &prep.m5ps_ord, &snap_base))
        .expect("spawn auto-lsp");
    let lsp_pid = cli.child.id().expect("auto-lsp pid");
    cli.initialize(Some(root_uri)).await.expect("initialize");

    // Step 1: open both clean files
    let mark = cli.seen.len();
    cli.notify("textDocument/didOpen", open_params(&util_uri, 1, UTIL_GOOD))
        .await
        .unwrap();
    cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
        .await
        .unwrap();
    cli.wait_for_publishes(mark, &[(&main_uri, 1), (&util_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("clean open publishes");
    assert!(diagnostics_of(cli.publishes_since(&main_uri, mark).last().unwrap()).is_empty());
    assert!(diagnostics_of(cli.publishes_since(&util_uri, mark).last().unwrap()).is_empty());

    let pids_1 = find_service_pids(lsp_pid);
    assert_eq!(
        pids_1.len(),
        1,
        "expected exactly 1 persistent m5ps child: {pids_1:?}"
    );
    let stable_pid = pids_1[0];
    let w1 = applied_witnesses(&cli.seen, mark).pop().expect("w1");

    // Step 2: unsaved bad dependency in util.at -> (0,28)..(0,34) "nosuch"
    let mark = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&util_uri, 2, UTIL_BAD),
    )
    .await
    .unwrap();
    cli.wait_for_publishes(mark, &[(&util_uri, 2), (&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("bad util publish");
    let util_pub = cli.publishes_since(&util_uri, mark).pop().unwrap().clone();
    let main_pub = cli.publishes_since(&main_uri, mark).pop().unwrap().clone();
    let got_v2 = normalize_lsp_publish("util.at", UTIL_BAD, &util_pub);
    assert_eq!(got_v2.len(), 1);
    assert_eq!(got_v2[0].code, "bind.unresolved");
    assert_eq!(got_v2[0].range, (0, 28, 0, 34));
    assert_eq!(got_v2[0].slice, "nosuch");
    assert!(diagnostics_of(&main_pub).is_empty());

    assert_eq!(find_service_pids(lsp_pid), vec![stable_pid]);
    let w2 = applied_witnesses(&cli.seen, mark).pop().expect("w2");
    assert_eq!(w2.conn_gen, w1.conn_gen);
    assert_eq!(w2.session_token, w1.session_token);
    assert!(
        w2.seq > w1.seq,
        "seq must strictly increase: {w1:?} -> {w2:?}"
    );

    // Step 3: CRLF + CJK + emoji UTF-16 range -> (1,28)..(1,34)
    let mark = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&util_uri, 3, UTIL_CJK_CRLF),
    )
    .await
    .unwrap();
    cli.wait_for_publishes(mark, &[(&util_uri, 3), (&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("cjk/crlf publish");
    let util_cjk_pub = cli.publishes_since(&util_uri, mark).pop().unwrap().clone();
    let got_v3 = normalize_lsp_publish("util.at", UTIL_CJK_CRLF, &util_cjk_pub);
    assert_eq!(got_v3.len(), 1);
    assert_eq!(got_v3[0].code, "bind.unresolved");
    assert_eq!(got_v3[0].range, (1, 28, 1, 34));
    assert_eq!(got_v3[0].slice, "nosuch");
    assert_eq!(find_service_pids(lsp_pid), vec![stable_pid]);
    let w3 = applied_witnesses(&cli.seen, mark).pop().expect("w3");
    assert!(w3.seq > w2.seq);

    // Step 4: repair util.at v4 + break main.at v2 cross-file call
    let mark = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&util_uri, 4, UTIL_GOOD),
    )
    .await
    .unwrap();
    cli.notify(
        "textDocument/didChange",
        change_params(&main_uri, 2, MAIN_BAD_CALL),
    )
    .await
    .unwrap();
    cli.wait_for_publishes(mark, &[(&util_uri, 4), (&main_uri, 2)], PUBLISH_WAIT)
        .await
        .expect("cross-file edit publish");
    let util_v4 = cli.publishes_since(&util_uri, mark).pop().unwrap().clone();
    let main_v2 = cli.publishes_since(&main_uri, mark).pop().unwrap().clone();
    assert!(diagnostics_of(&util_v4).is_empty(), "util.at v4 must clear");
    let got_main_v2 = normalize_lsp_publish("main.at", MAIN_BAD_CALL, &main_v2);
    assert_eq!(got_main_v2.len(), 1);
    assert_eq!(got_main_v2[0].code, "bind.unresolved");
    assert_eq!(got_main_v2[0].slice, "hello2");
    assert_eq!(find_service_pids(lsp_pid), vec![stable_pid]);
    let w4 = applied_witnesses(&cli.seen, mark).pop().expect("w4");
    assert!(w4.seq > w3.seq);

    // Step 5: EOF empty range on main.at v3
    let mark = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&main_uri, 3, FSTR_BAD),
    )
    .await
    .unwrap();
    cli.wait_for_publishes(mark, &[(&main_uri, 3), (&util_uri, 4)], PUBLISH_WAIT)
        .await
        .expect("eof publish");
    let main_v3 = cli.publishes_since(&main_uri, mark).pop().unwrap().clone();
    let got_eof = normalize_lsp_publish("main.at", FSTR_BAD, &main_v3);
    assert_eq!(got_eof.len(), 1);
    assert_eq!(got_eof[0].code, "source.fstr-syntax");
    let (el, ec) = position_oracle(FSTR_BAD, FSTR_BAD.len());
    assert_eq!(got_eof[0].range, (el, ec, el, ec));
    assert_eq!(got_eof[0].slice, "");

    // Step 6: repair main.at v4 -> clean clear on both files
    let mark = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&main_uri, 4, MAIN_GOOD),
    )
    .await
    .unwrap();
    cli.wait_for_publishes(mark, &[(&main_uri, 4), (&util_uri, 4)], PUBLISH_WAIT)
        .await
        .expect("final repair clear");
    assert!(diagnostics_of(cli.publishes_since(&main_uri, mark).last().unwrap()).is_empty());
    assert!(diagnostics_of(cli.publishes_since(&util_uri, mark).last().unwrap()).is_empty());
    assert_eq!(find_service_pids(lsp_pid), vec![stable_pid]);
    assert_only_aace_sources(&cli.seen);

    // Independent single-check (M4PC/1) oracle verification across all 4 diagnostic steps in parallel
    let (oracle_v2, oracle_v3, oracle_main_v2, oracle_eof) = std::thread::scope(|s| {
        let h1 = s.spawn(|| {
            oracle_m4pc_diagnostics(
                &prep.m4pc_tool,
                &prep.m4pc_ord,
                &oracle_snap.join("s2"),
                "util.at",
                &[("util.at", 2, 1, UTIL_BAD), ("main.at", 1, 1, MAIN_GOOD)],
            )
        });
        let h2 = s.spawn(|| {
            oracle_m4pc_diagnostics(
                &prep.m4pc_tool,
                &prep.m4pc_ord,
                &oracle_snap.join("s3"),
                "util.at",
                &[
                    ("util.at", 3, 1, UTIL_CJK_CRLF),
                    ("main.at", 1, 1, MAIN_GOOD),
                ],
            )
        });
        let h3 = s.spawn(|| {
            oracle_m4pc_diagnostics(
                &prep.m4pc_tool,
                &prep.m4pc_ord,
                &oracle_snap.join("s4"),
                "main.at",
                &[
                    ("main.at", 2, 1, MAIN_BAD_CALL),
                    ("util.at", 4, 1, UTIL_GOOD),
                ],
            )
        });
        let h4 = s.spawn(|| {
            oracle_m4pc_diagnostics(
                &prep.m4pc_tool,
                &prep.m4pc_ord,
                &oracle_snap.join("s5"),
                "main.at",
                &[("main.at", 3, 1, FSTR_BAD), ("util.at", 4, 1, UTIL_GOOD)],
            )
        });
        (
            h1.join().unwrap(),
            h2.join().unwrap(),
            h3.join().unwrap(),
            h4.join().unwrap(),
        )
    });
    assert_eq!(
        got_v2, oracle_v2,
        "M5PS LSP v2 must match independent M4PC/1 oracle"
    );
    assert_eq!(
        got_v3, oracle_v3,
        "M5PS LSP v3 CJK/CRLF must match M4PC/1 oracle"
    );
    assert_eq!(
        got_main_v2, oracle_main_v2,
        "M5PS LSP cross-file must match M4PC/1 oracle"
    );
    assert_eq!(got_eof, oracle_eof, "M5PS LSP EOF must match M4PC/1 oracle");

    // Disk untouched
    assert_eq!(std::fs::read_to_string(&main_path).unwrap(), MAIN_GOOD);
    assert_eq!(std::fs::read_to_string(&util_path).unwrap(), UTIL_GOOD);

    // Clean shutdown with zero server resources & zero lingering child processes
    let shutdown_mark = cli.seen.len();
    shutdown_and_drain(&mut cli).await.expect("shutdown");
    let logs = extract_log_messages(&cli.seen, shutdown_mark);
    assert!(
        logs.iter().any(|l| l.contains("final_stats=(sessions=0 results=0 holds=0 refs=0 rows=0 bytes=0)")),
        "expected zero final_stats on healthy shutdown; logs: {logs:#?}"
    );
    assert!(
        wait_pid_dead(stable_pid, Duration::from_secs(2)),
        "m5ps child must exit"
    );
    assert_snap_base_empty(&snap_base);

    eprintln!(
        "v01_ordinary_two_file_continuous_edits_utf16_and_m4pc_parity: {:.3}s (pid={stable_pid})",
        started.elapsed().as_secs_f64()
    );
}

// ---------------------------------------------------------------------------
// V-01 / AC-01: Component single-session 3 generations (good -> bad -> repaired)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn v01_component_single_session_three_generations_and_m4pc_parity() {
    let started = Instant::now();
    let Some(prep) = prepared_m6_or_skip() else {
        return;
    };

    let ws = TempWorkspace::new("ui-294-v01-comp");
    let main_path = ws.write("main.at", COMP_SELECTDAY_GOOD);
    let main_uri = file_uri(&main_path);
    let root_uri = file_uri(ws.root());
    let snap_base = ws.snap_base();
    let oracle_snap = ws.group.join("oracle-snaps");

    // Launch independent single-check (M4PC/1) component oracle concurrently
    // with the 3-generation M5PS/1 persistent LSP session flow.
    let oracle_handle = {
        let tool = prep.m4pc_tool.clone();
        let fe = prep.m4pc_comp.clone();
        let snap = oracle_snap.clone();
        std::thread::spawn(move || {
            oracle_m4pc_diagnostics(
                &tool,
                &fe,
                &snap,
                "main.at",
                &[("main.at", 2, 1, COMP_SELECTDAY_BAD)],
            )
        })
    };

    let mut cli = LspCli::spawn(m5_command(&prep.m5ps_tool, &prep.m5ps_comp, &snap_base))
        .expect("spawn auto-lsp component");
    let lsp_pid = cli.child.id().expect("auto-lsp pid");
    cli.initialize(Some(root_uri)).await.expect("initialize");

    // Gen 1: good -> empty
    let m1 = cli.seen.len();
    cli.notify(
        "textDocument/didOpen",
        open_params(&main_uri, 1, COMP_SELECTDAY_GOOD),
    )
    .await
    .unwrap();
    cli.wait_for_publishes(m1, &[(&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("comp gen 1 good");
    assert!(diagnostics_of(cli.publishes_since(&main_uri, m1).last().unwrap()).is_empty());
    let pids = find_service_pids(lsp_pid);
    assert_eq!(
        pids.len(),
        1,
        "single persistent component service: {pids:?}"
    );
    let stable_pid = pids[0];
    let w1 = applied_witnesses(&cli.seen, m1).pop().expect("comp w1");

    // Gen 2: bad SelectDay(.d, .s) -> (3,42)..(3,44) and (3,46)..(3,48)
    let m2 = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&main_uri, 2, COMP_SELECTDAY_BAD),
    )
    .await
    .unwrap();
    cli.wait_for_publishes(m2, &[(&main_uri, 2)], PUBLISH_WAIT)
        .await
        .expect("comp gen 2 bad");
    let bad_pub = cli.publishes_since(&main_uri, m2).pop().unwrap().clone();
    let got_bad = normalize_lsp_publish("main.at", COMP_SELECTDAY_BAD, &bad_pub);
    assert_eq!(
        got_bad,
        vec![
            NormalizedDiag {
                file: "main.at".into(),
                code: "source.type-mismatch".into(),
                range: (3, 42, 3, 44),
                slice: ".d".into(),
            },
            NormalizedDiag {
                file: "main.at".into(),
                code: "source.type-mismatch".into(),
                range: (3, 46, 3, 48),
                slice: ".s".into(),
            },
        ]
    );
    assert_eq!(find_service_pids(lsp_pid), vec![stable_pid]);
    let w2 = applied_witnesses(&cli.seen, m2).pop().expect("comp w2");
    assert_eq!(w2.conn_gen, w1.conn_gen);
    assert_eq!(w2.session_token, w1.session_token);
    assert!(w2.seq > w1.seq);

    // Gen 3: repaired SelectDay(.s, .d) -> explicit clear
    let m3 = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&main_uri, 3, COMP_SELECTDAY_GOOD),
    )
    .await
    .unwrap();
    cli.wait_for_publishes(m3, &[(&main_uri, 3)], PUBLISH_WAIT)
        .await
        .expect("comp gen 3 repaired");
    let rep_pub = cli.publishes_since(&main_uri, m3).pop().unwrap().clone();
    assert_eq!(version_of(&rep_pub), Some(3));
    assert!(
        diagnostics_of(&rep_pub).is_empty(),
        "repaired component must clear"
    );
    assert_eq!(find_service_pids(lsp_pid), vec![stable_pid]);
    let w3 = applied_witnesses(&cli.seen, m3).pop().expect("comp w3");
    assert_eq!(w3.conn_gen, w1.conn_gen);
    assert_eq!(w3.session_token, w1.session_token);
    assert!(w3.seq > w2.seq);

    let oracle_bad = oracle_handle
        .join()
        .expect("component M4PC/1 oracle thread");
    assert_eq!(
        got_bad, oracle_bad,
        "component M5PS LSP must match M4PC/1 oracle"
    );

    assert_only_aace_sources(&cli.seen);
    assert_eq!(
        std::fs::read_to_string(&main_path).unwrap(),
        COMP_SELECTDAY_GOOD,
        "disk file must remain untouched"
    );

    let sm = cli.seen.len();
    shutdown_and_drain(&mut cli).await.expect("shutdown");
    let logs = extract_log_messages(&cli.seen, sm);
    assert!(
        logs.iter().any(|l| l.contains("final_stats=(sessions=0 results=0 holds=0 refs=0 rows=0 bytes=0)")),
        "expected zero final_stats on component shutdown; logs: {logs:#?}"
    );
    assert!(wait_pid_dead(stable_pid, Duration::from_secs(2)));
    assert_snap_base_empty(&snap_base);

    eprintln!(
        "v01_component_single_session_three_generations_and_m4pc_parity: {:.3}s (pid={stable_pid} seqs={},{},{})",
        started.elapsed().as_secs_f64(),
        w1.seq,
        w2.seq,
        w3.seq
    );
}

// ---------------------------------------------------------------------------
// V-02 / AC-02: Stale generation, close+reopen, same-version bytes, cancel, no-exec
// ---------------------------------------------------------------------------

#[tokio::test]
async fn v02_negative_controls_stale_reopen_same_version_bytes_cancel_and_no_exec() {
    let started = Instant::now();
    let Some(prep) = prepared_m6_or_skip() else {
        return;
    };

    let ws = TempWorkspace::new("ui-294-v02-ctrl");
    let marker = ws.group.join("side-effect-marker.txt");
    let side_effect_main = format!(
        "use ws.util.hello\nfn main() int {{\n    let p = \"{}\"\n    return hello()\n}}\n",
        marker.display()
    );
    let main_path = ws.write("main.at", &side_effect_main);
    let util_path = ws.write("util.at", UTIL_GOOD);
    let main_uri = file_uri(&main_path);
    let util_uri = file_uri(&util_path);
    let root_uri = file_uri(ws.root());
    let snap_base = ws.snap_base();

    // Part A: Real auto-lsp stdio close+reopen same URI & same-version byte change
    let mut cli = LspCli::spawn(m5_command(&prep.m5ps_tool, &prep.m5ps_ord, &snap_base))
        .expect("spawn auto-lsp");
    let lsp_pid = cli.child.id().unwrap();
    cli.initialize(Some(root_uri)).await.unwrap();

    let mark = cli.seen.len();
    cli.notify(
        "textDocument/didOpen",
        open_params(&main_uri, 1, &side_effect_main),
    )
    .await
    .unwrap();
    cli.notify("textDocument/didOpen", open_params(&util_uri, 1, UTIL_BAD))
        .await
        .unwrap();
    cli.wait_for_publishes(mark, &[(&main_uri, 1), (&util_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("initial bad publish");
    assert_eq!(
        diagnostics_of(cli.publishes_since(&util_uri, mark).last().unwrap()).len(),
        1
    );
    assert!(!marker.exists(), "checking must never execute user code");
    let stable_pid = find_service_pids(lsp_pid)[0];

    // Close util.at -> must NOT publish or clear
    let close_mark = cli.seen.len();
    cli.notify("textDocument/didClose", close_params(&util_uri))
        .await
        .unwrap();
    cli.settle(Duration::from_millis(200)).await.unwrap();
    assert!(
        !cli.any_publish_since(close_mark),
        "didClose alone must not publish or clear"
    );

    // Reopen SAME URI with SAME version 1 but clean bytes -> advances open_epoch and recovers!
    let reopen_mark = cli.seen.len();
    cli.notify("textDocument/didOpen", open_params(&util_uri, 1, UTIL_GOOD))
        .await
        .unwrap();
    cli.wait_for_publishes(reopen_mark, &[(&main_uri, 1), (&util_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("reopen recovery");
    assert!(
        diagnostics_of(cli.publishes_since(&util_uri, reopen_mark).last().unwrap()).is_empty(),
        "reopen with clean content must clear"
    );
    assert_eq!(find_service_pids(lsp_pid), vec![stable_pid]);

    // Same version v2 bad -> then SAME version v2 with DIFFERENT (good) bytes
    let m_bad = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&util_uri, 2, UTIL_BAD),
    )
    .await
    .unwrap();
    cli.wait_for_publishes(m_bad, &[(&util_uri, 2), (&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("v2 bad");
    assert_eq!(
        diagnostics_of(cli.publishes_since(&util_uri, m_bad).last().unwrap()).len(),
        1
    );

    let m_same_v = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&util_uri, 2, UTIL_GOOD),
    )
    .await
    .unwrap();
    cli.wait_for_publishes(m_same_v, &[(&util_uri, 2), (&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("same-version different-bytes clear");
    assert!(
        diagnostics_of(cli.publishes_since(&util_uri, m_same_v).last().unwrap()).is_empty(),
        "same version with repaired bytes must re-check and clear"
    );
    assert!(!marker.exists(), "user program never executed");
    cli.shutdown().await.unwrap();
    assert!(wait_pid_dead(stable_pid, Duration::from_secs(2)));
    assert_snap_base_empty(&snap_base);

    // Part B: Direct M5SessionManager + admit_m5_publication negative controls
    // (late stale generation, same-version byte drift, cancel, reopen epoch mismatch)
    let mgr_snap = ws.group.join("mgr-snaps");
    let cfg = M5Config {
        tool: prep.m5ps_tool.clone(),
        frontend: prep.m5ps_ord.dir.clone(),
        expected_identity: prep.m5ps_ord.identity.clone(),
        config: CONFIG_ORDINARY.into(),
        snap_root: Some(mgr_snap.clone()),
        timeout: DEFAULT_CHECK_TIMEOUT,
    };
    let key = ConnectionKey::new(ws.root().to_path_buf(), &cfg);
    let mut mgr = M5SessionManager::new();

    let make_snap = |util_text: &str, ver: i32, epoch: u64| {
        let docs = vec![
            DocumentSnapshot {
                uri: main_uri.clone(),
                version: 1,
                generation: 1,
                open_epoch: 1,
                content: MAIN_GOOD.to_string(),
            },
            DocumentSnapshot {
                uri: util_uri.clone(),
                version: ver,
                generation: ver as u64,
                open_epoch: epoch,
                content: util_text.to_string(),
            },
        ];
        snapshot_from_documents(
            &docs,
            Some(ws.root()),
            &main_uri,
            CONFIG_ORDINARY,
            &prep.m5ps_ord.identity,
        )
        .unwrap()
    };

    // 1) Publish bad v1
    let snap_bad_v1 = make_snap(UTIL_BAD, 1, 1);
    let sub1 = mgr
        .submit_check(&key, &cfg, &prep.m5ps_ord, "req-1", &snap_bad_v1)
        .unwrap();
    let comp1 = mgr
        .complete_and_hold(&key, sub1, &snap_bad_v1, None, false)
        .unwrap();
    let pub1 = match comp1.outcome {
        CheckOutcome::Published(p) => p,
        other => panic!("expected Published, got {other:?}"),
    };
    let adm1 = admit_m5_publication(
        comp1.connection_gen,
        &comp1.invalidation,
        comp1.session_token,
        "req-1",
        &snap_bad_v1,
        &pub1,
        false,
        Ok(&snap_bad_v1),
        Some(&prep.m5ps_ord.identity),
    );
    assert!(matches!(adm1, M5Admission::Applied(_)));

    // 2) Late-arriving stale generation: submit old (v2 good), supersede with new (v3 bad),
    //    complete old late -> server refuses (rc=13), last_good preserved!
    let snap_good_v2 = make_snap(UTIL_GOOD, 2, 1);
    let sub_old = mgr
        .submit_check(&key, &cfg, &prep.m5ps_ord, "req-old", &snap_good_v2)
        .unwrap();
    let snap_bad_v3 = make_snap(UTIL_BAD, 3, 1);
    let sub_new = mgr
        .submit_check(&key, &cfg, &prep.m5ps_ord, "req-new", &snap_bad_v3)
        .unwrap();
    let late_comp = mgr
        .complete_and_hold(&key, sub_old, &snap_good_v2, None, false)
        .unwrap();
    match late_comp.outcome {
        CheckOutcome::Refused(ref r) => {
            assert_eq!(r.rc, 13, "stale generation must return rc=13: {r:?}");
            assert_eq!(r.envelope.publish_intent, PublishIntent::RetainLastGood);
        }
        other => panic!("late stale gen must be Refused, got {other:?}"),
    }
    // Complete the newer v3 cleanly
    let comp_new = mgr
        .complete_and_hold(&key, sub_new, &snap_bad_v3, None, false)
        .unwrap();
    assert!(matches!(comp_new.outcome, CheckOutcome::Published(_)));

    // 3) Same version with different bytes: submit good v4, complete against mutated v4 -> rc=18!
    let snap_good_v4 = make_snap(UTIL_GOOD, 4, 1);
    let snap_mut_v4 = make_snap(UTIL_BAD, 4, 1);
    let sub_v4 = mgr
        .submit_check(&key, &cfg, &prep.m5ps_ord, "req-v4", &snap_good_v4)
        .unwrap();
    let comp_v4 = mgr
        .complete_and_hold(&key, sub_v4, &snap_mut_v4, None, false)
        .unwrap();
    match comp_v4.outcome {
        CheckOutcome::Refused(ref r) => {
            assert_eq!(r.rc, 18, "same-version byte drift must return rc=18: {r:?}");
            assert_eq!(r.envelope.publish_intent, PublishIntent::RetainLastGood);
        }
        other => panic!("same-version byte drift must be Refused, got {other:?}"),
    }

    // 4) Explicit cancellation: submit v5 good, cancel_submitted, then complete -> rc=5 Cancelled
    let snap_good_v5 = make_snap(UTIL_GOOD, 5, 1);
    let mut sub_v5 = mgr
        .submit_check(&key, &cfg, &prep.m5ps_ord, "req-v5", &snap_good_v5)
        .unwrap();
    let cancel_reply = mgr.cancel_submitted(&key, &mut sub_v5).unwrap();
    assert_eq!(cancel_reply.rc, 0);
    let comp_v5 = mgr
        .complete_and_hold(&key, sub_v5, &snap_good_v5, None, false)
        .unwrap();
    match comp_v5.outcome {
        CheckOutcome::Refused(ref r) => {
            assert_eq!(r.terminal, ServiceTerminalKind::Cancelled);
            assert_eq!(r.envelope.publish_intent, PublishIntent::RetainLastGood);
        }
        other => panic!("cancelled check must be Refused, got {other:?}"),
    }

    // 5) Admission gate negative checks on a real PublishableCheck:
    //    cancelled=true, reopened epoch, same-version different bytes, wrong frontend
    let adm_cancel = admit_m5_publication(
        comp1.connection_gen,
        &comp1.invalidation,
        comp1.session_token,
        "req-1",
        &snap_bad_v1,
        &pub1,
        true,
        Ok(&snap_bad_v1),
        Some(&prep.m5ps_ord.identity),
    );
    assert!(matches!(adm_cancel, M5Admission::Cancelled));

    let snap_reopened_v1 = make_snap(UTIL_BAD, 1, 2);
    let adm_reopen = admit_m5_publication(
        comp1.connection_gen,
        &comp1.invalidation,
        comp1.session_token,
        "req-1",
        &snap_bad_v1,
        &pub1,
        false,
        Ok(&snap_reopened_v1),
        Some(&prep.m5ps_ord.identity),
    );
    assert!(matches!(adm_reopen, M5Admission::DocumentsChanged));

    let snap_same_ver_diff_bytes = make_snap(UTIL_GOOD, 1, 1);
    let adm_bytes = admit_m5_publication(
        comp1.connection_gen,
        &comp1.invalidation,
        comp1.session_token,
        "req-1",
        &snap_bad_v1,
        &pub1,
        false,
        Ok(&snap_same_ver_diff_bytes),
        Some(&prep.m5ps_ord.identity),
    );
    assert!(matches!(adm_bytes, M5Admission::DocumentsChanged));

    let wrong_fe = flipped_hex64(&prep.m5ps_ord.identity);
    let adm_fe = admit_m5_publication(
        comp1.connection_gen,
        &comp1.invalidation,
        comp1.session_token,
        "req-1",
        &snap_bad_v1,
        &pub1,
        false,
        Ok(&snap_bad_v1),
        Some(&wrong_fe),
    );
    assert!(matches!(adm_fe, M5Admission::FrontendChanged));

    let summaries = mgr.shutdown_all();
    assert_eq!(summaries.len(), 1);
    assert!(summaries[0].final_stats.unwrap().is_zero_resources());
    assert_snap_base_empty(&mgr_snap);

    eprintln!(
        "v02_negative_controls_stale_reopen_same_version_bytes_cancel_and_no_exec: {:.3}s",
        started.elapsed().as_secs_f64()
    );
}

// ---------------------------------------------------------------------------
// V-02 / AC-02: Wrong identity, cross-workspace isolation & corrupted response
// ---------------------------------------------------------------------------

#[tokio::test]
async fn v02_wrong_identity_cross_workspace_and_corrupted_response_preserve_last_good() {
    let started = Instant::now();
    let Some(prep) = prepared_m6_or_skip() else {
        return;
    };

    // (A) Wrong identity at startup: must report error, spawn 0 service procs, never publish/fallback
    {
        let ws = TempWorkspace::new("ui-294-v02-badid");
        let main_path = ws.write("main.at", MAIN_GOOD);
        let main_uri = file_uri(&main_path);
        let root_uri = file_uri(ws.root());
        let snap_base = ws.snap_base();

        let mut cmd = m5_command(&prep.m5ps_tool, &prep.m5ps_ord, &snap_base);
        cmd.env(
            "AUTO_LSP_M5_PROJECT_SESSION_IDENTITY",
            flipped_hex64(&prep.m5ps_ord.identity),
        );
        let mut cli = LspCli::spawn(cmd).unwrap();
        let lsp_pid = cli.child.id().unwrap();
        let mark = cli.seen.len();
        cli.initialize(Some(root_uri)).await.unwrap();
        cli.wait_for_show_message(mark, "m5.config/frontend-identity-mismatch", SHOW_WAIT)
            .await
            .expect("wrong identity reported");
        let open_mark = cli.seen.len();
        cli.notify("textDocument/didOpen", open_params(&main_uri, 1, UTIL_BAD))
            .await
            .unwrap();
        cli.settle(Duration::from_millis(250)).await.unwrap();
        assert!(
            !cli.any_publish_since(open_mark),
            "must not publish or fallback"
        );
        assert!(
            find_service_pids(lsp_pid).is_empty(),
            "must not spawn service"
        );
        cli.shutdown().await.unwrap();
        assert_snap_base_empty(&snap_base);
    }

    // (B) Mid-session frontend identity tampering + cross-workspace rejection
    {
        let ws_a = TempWorkspace::new("ui-294-v02-wsa");
        let ws_b = TempWorkspace::new("ui-294-v02-wsb");
        let fe_copy_dir = ws_a.group.join("fe-copy");
        copy_m5_frontend(&prep.m5ps_ord.dir, &fe_copy_dir);
        let fe_copy = PreparedM5psFrontend::load(&fe_copy_dir, CONFIG_ORDINARY).unwrap();

        let main_a = ws_a.write("main.at", MAIN_GOOD);
        let util_a = ws_a.write("util.at", UTIL_GOOD);
        let other_b = ws_b.write("other.at", UTIL_BAD);
        let main_a_uri = file_uri(&main_a);
        let util_a_uri = file_uri(&util_a);
        let other_b_uri = file_uri(&other_b);
        let snap_base = ws_a.snap_base();

        let mut cli = LspCli::spawn(m5_command(&prep.m5ps_tool, &fe_copy, &snap_base)).unwrap();
        cli.initialize(Some(file_uri(ws_a.root()))).await.unwrap();

        let mark = cli.seen.len();
        cli.notify(
            "textDocument/didOpen",
            open_params(&main_a_uri, 1, MAIN_GOOD),
        )
        .await
        .unwrap();
        cli.notify(
            "textDocument/didOpen",
            open_params(&util_a_uri, 1, UTIL_BAD),
        )
        .await
        .unwrap();
        cli.wait_for_publishes(mark, &[(&main_a_uri, 1), (&util_a_uri, 1)], PUBLISH_WAIT)
            .await
            .expect("ws_a bad publish");
        assert_eq!(
            diagnostics_of(cli.publishes_since(&util_a_uri, mark).last().unwrap()).len(),
            1
        );

        // Open file from ws_b (outside ws_a) -> cross-project refusal, preserves ws_a last_good!
        let cross_mark = cli.seen.len();
        cli.notify(
            "textDocument/didOpen",
            open_params(&other_b_uri, 1, UTIL_BAD),
        )
        .await
        .unwrap();
        cli.wait_for_show_message(cross_mark, "m5.request/cross-project", SHOW_WAIT)
            .await
            .expect("cross-project rejection");
        assert!(
            !cli.any_publish_since(cross_mark),
            "cross-project rejection must not publish or clear"
        );
        // Close ws_b file so ws_a is clean again
        cli.notify("textDocument/didClose", close_params(&other_b_uri))
            .await
            .unwrap();

        // Tamper IDENTITY on disk mid-session -> refuses check, preserves ws_a last_good!
        std::fs::write(
            fe_copy_dir.join("IDENTITY"),
            format!("{}\n", flipped_hex64(&fe_copy.identity)),
        )
        .unwrap();
        let tamper_mark = cli.seen.len();
        cli.notify(
            "textDocument/didChange",
            change_params(&util_a_uri, 2, UTIL_GOOD),
        )
        .await
        .unwrap();
        cli.wait_for_show_message(tamper_mark, "m5.config/frontend-", SHOW_WAIT)
            .await
            .expect("tampered identity reported");
        assert!(
            !cli.any_publish_since(tamper_mark),
            "tampered frontend must not clear previous diagnostics"
        );
        // Restore IDENTITY -> ws_a recovers cleanly!
        std::fs::write(
            fe_copy_dir.join("IDENTITY"),
            format!("{}\n", fe_copy.identity),
        )
        .unwrap();
        let rec_mark = cli.seen.len();
        cli.notify(
            "textDocument/didChange",
            change_params(&util_a_uri, 3, UTIL_GOOD),
        )
        .await
        .unwrap();
        cli.wait_for_publishes(
            rec_mark,
            &[(&util_a_uri, 3), (&main_a_uri, 1)],
            PUBLISH_WAIT,
        )
        .await
        .expect("recovery after restoring identity");
        assert!(
            diagnostics_of(cli.publishes_since(&util_a_uri, rec_mark).last().unwrap()).is_empty()
        );
        cli.shutdown().await.unwrap();
        assert_snap_base_empty(&snap_base);

        // Also verify separate persistent connections per workspace in M5SessionManager
        let mgr_snap = ws_a.group.join("mgr-two-ws");
        let cfg = M5Config {
            tool: prep.m5ps_tool.clone(),
            frontend: prep.m5ps_ord.dir.clone(),
            expected_identity: prep.m5ps_ord.identity.clone(),
            config: CONFIG_ORDINARY.into(),
            snap_root: Some(mgr_snap.clone()),
            timeout: DEFAULT_CHECK_TIMEOUT,
        };
        let key_a = ConnectionKey::new(ws_a.root().to_path_buf(), &cfg);
        let key_b = ConnectionKey::new(ws_b.root().to_path_buf(), &cfg);
        let mut mgr = M5SessionManager::new();
        let sa = mgr
            .ensure_connected(&key_a, "ws", &cfg, &prep.m5ps_ord)
            .unwrap();
        let sb = mgr
            .ensure_connected(&key_b, "ws", &cfg, &prep.m5ps_ord)
            .unwrap();
        assert_eq!(mgr.connection_count(), 2);
        assert_ne!(sa.connection_gen, sb.connection_gen);
        assert_ne!(sa.owner, sb.owner);
        let sums = mgr.shutdown_all();
        assert_eq!(sums.len(), 2);
        for s in &sums {
            assert!(s.final_stats.unwrap().is_zero_resources());
        }
        assert_snap_base_empty(&mgr_snap);
    }

    // (C) Corrupted responses (bad header & bad BLAKE3 digest) preserve last_good & recover on reconnect
    {
        let ws = TempWorkspace::new("ui-294-v02-corrupt");
        let main_path = ws.write("main.at", MAIN_GOOD);
        let util_path = ws.write("util.at", UTIL_GOOD);
        let main_uri = file_uri(&main_path);
        let util_uri = file_uri(&util_path);
        let snap_base = ws.snap_base();
        let flag = ws.group.join("relay-flag");
        let gc_pid = ws.group.join("gc-pid");
        let relay = ws.group.join("relay-m5ps");
        write_relay_wrapper(&prep.m5ps_tool, &flag, &gc_pid, &relay);

        let mut cli = LspCli::spawn(m5_command(&relay, &prep.m5ps_ord, &snap_base)).unwrap();
        cli.initialize(Some(file_uri(ws.root()))).await.unwrap();

        let mark = cli.seen.len();
        cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
            .await
            .unwrap();
        cli.notify("textDocument/didOpen", open_params(&util_uri, 1, UTIL_BAD))
            .await
            .unwrap();
        cli.wait_for_publishes(mark, &[(&main_uri, 1), (&util_uri, 1)], PUBLISH_WAIT)
            .await
            .expect("initial bad diag before corruption");
        assert_eq!(
            diagnostics_of(cli.publishes_since(&util_uri, mark).last().unwrap()).len(),
            1
        );

        let mut ver = 1i64;
        for (mode, needle) in [
            ("corrupt-header", "m5.frame/"),
            ("corrupt-digest", "m5.frame/"),
        ] {
            std::fs::write(&flag, mode).unwrap();
            ver += 1;
            let c_mark = cli.seen.len();
            cli.notify(
                "textDocument/didChange",
                change_params(&util_uri, ver, UTIL_GOOD),
            )
            .await
            .unwrap();
            cli.wait_for_show_message(c_mark, needle, SHOW_WAIT)
                .await
                .unwrap_or_else(|e| panic!("mode {mode}: {e}"));
            assert!(
                !cli.any_publish_since(c_mark),
                "corrupted response ({mode}) must neither publish nor clear"
            );
            // Clear flag so next edit reconnects cleanly to a fresh persistent service
            let _ = std::fs::remove_file(&flag);
            ver += 1;
            let r_mark = cli.seen.len();
            cli.notify(
                "textDocument/didChange",
                change_params(&util_uri, ver, UTIL_BAD),
            )
            .await
            .unwrap();
            cli.wait_for_publishes(r_mark, &[(&util_uri, ver), (&main_uri, 1)], PUBLISH_WAIT)
                .await
                .expect("reconnect after corruption");
        }

        // Final repair clears cleanly
        ver += 1;
        let final_mark = cli.seen.len();
        cli.notify(
            "textDocument/didChange",
            change_params(&util_uri, ver, UTIL_GOOD),
        )
        .await
        .unwrap();
        cli.wait_for_publishes(
            final_mark,
            &[(&util_uri, ver), (&main_uri, 1)],
            PUBLISH_WAIT,
        )
        .await
        .expect("final clean clear after corrupt recovery");
        assert!(
            diagnostics_of(cli.publishes_since(&util_uri, final_mark).last().unwrap()).is_empty()
        );
        cli.shutdown().await.unwrap();
        assert_snap_base_empty(&snap_base);
    }

    eprintln!(
        "v02_wrong_identity_cross_workspace_and_corrupted_response_preserve_last_good: {:.3}s",
        started.elapsed().as_secs_f64()
    );
}

// ---------------------------------------------------------------------------
// V-03 / AC-03: 30-round continuous editing + old-hold read-only survival + zero stats
// ---------------------------------------------------------------------------

#[tokio::test]
async fn v03_thirty_round_continuous_editing_holds_and_zero_terminal_resources() {
    let started = Instant::now();
    let Some(prep) = prepared_m6_or_skip() else {
        return;
    };

    // Part A: 30 continuous rounds (good -> bad -> repaired x 10) over real auto-lsp stdio
    let ws = TempWorkspace::new("ui-294-v03-30r");
    let main_path = ws.write("main.at", MAIN_GOOD);
    let util_path = ws.write("util.at", UTIL_GOOD);
    let main_uri = file_uri(&main_path);
    let util_uri = file_uri(&util_path);
    let snap_base = ws.snap_base();

    let mut cli = LspCli::spawn(m5_command(&prep.m5ps_tool, &prep.m5ps_ord, &snap_base))
        .expect("spawn auto-lsp 30r");
    let lsp_pid = cli.child.id().unwrap();
    cli.initialize(Some(file_uri(ws.root()))).await.unwrap();

    cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
        .await
        .unwrap();
    let m0 = cli.seen.len();
    cli.notify("textDocument/didOpen", open_params(&util_uri, 1, UTIL_GOOD))
        .await
        .unwrap();
    cli.wait_for_publishes(m0, &[(&util_uri, 1), (&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("round 1");

    let pids = find_service_pids(lsp_pid);
    assert_eq!(pids.len(), 1);
    let stable_pid = pids[0];
    let first_w = applied_witnesses(&cli.seen, m0)
        .pop()
        .expect("first witness");
    let mut prev_seq = first_w.seq;

    for round in 2..=30i64 {
        let phase = (round - 1) % 3; // 0 = good, 1 = bad, 2 = repaired
        let text = if phase == 1 { UTIL_BAD } else { UTIL_GOOD };
        let mark = cli.seen.len();
        cli.notify(
            "textDocument/didChange",
            change_params(&util_uri, round, text),
        )
        .await
        .unwrap();
        cli.wait_for_publishes(mark, &[(&util_uri, round), (&main_uri, 1)], PUBLISH_WAIT)
            .await
            .unwrap_or_else(|e| panic!("round {round} failed: {e}"));

        let util_pub = cli.publishes_since(&util_uri, mark).pop().unwrap().clone();
        let diags = diagnostics_of(&util_pub);
        if phase == 1 {
            assert_eq!(diags.len(), 1, "round {round} bad must report 1 diag");
            assert_eq!(diags[0]["code"].as_str(), Some("bind.unresolved"));
            assert_eq!(range_slice(UTIL_BAD, &diags[0]["range"]), "nosuch");
        } else {
            assert!(diags.is_empty(), "round {round} good/repaired must clear");
        }

        let w = applied_witnesses(&cli.seen, mark)
            .pop()
            .unwrap_or_else(|| panic!("round {round} missing applied witness"));
        assert_eq!(
            w.conn_gen, first_w.conn_gen,
            "round {round} conn_gen drifted"
        );
        assert_eq!(
            w.session_token, first_w.session_token,
            "round {round} session_token drifted"
        );
        assert!(
            w.seq > prev_seq,
            "round {round} seq must strictly increase ({prev_seq} -> {})",
            w.seq
        );
        assert!(
            w.raw.contains("holds=1") && w.raw.contains("results=1"),
            "round {round} old hold must be released immediately: {}",
            w.raw
        );
        prev_seq = w.seq;
    }

    assert_eq!(
        find_service_pids(lsp_pid),
        vec![stable_pid],
        "single persistent m5ps process across all 30 rounds"
    );
    assert_only_aace_sources(&cli.seen);

    let sm = cli.seen.len();
    shutdown_and_drain(&mut cli).await.expect("shutdown 30r");
    let logs = extract_log_messages(&cli.seen, sm);
    let shutdown_line = logs
        .iter()
        .find(|l| l.starts_with("m5-project-session: shutdown "))
        .expect("shutdown log line");
    assert!(
        shutdown_line.contains("final_stats=(sessions=0 results=0 holds=0 refs=0 rows=0 bytes=0)"),
        "healthy 30-round shutdown must reach zero counts: {shutdown_line}"
    );
    assert!(
        shutdown_line.contains("exit_code=Some(0)"),
        "healthy shutdown must exit 0: {shutdown_line}"
    );
    assert!(wait_pid_dead(stable_pid, Duration::from_secs(2)));
    assert_snap_base_empty(&snap_base);

    eprintln!(
        "v03_thirty_round_continuous_editing_holds_and_zero_terminal_resources: {:.3}s (pid={stable_pid} final_seq={prev_seq} {shutdown_line})",
        started.elapsed().as_secs_f64()
    );
}

#[tokio::test]
async fn v03_old_hold_read_only_survival_across_replace_and_close() {
    let started = Instant::now();
    let Some(prep) = prepared_m6_or_skip() else {
        return;
    };

    // Verify old ResultHold read-only survival across replacement & session close until final release
    let ws = TempWorkspace::new("ui-294-v03-hold");
    let hold_snap_dir = ws.group.join("hold-snaps");
    let sess_cfg =
        ServiceSessionConfig::new(&prep.m5ps_tool, prep.m5ps_ord.clone(), &hold_snap_dir)
            .unwrap()
            .with_request_timeout(DEFAULT_CHECK_TIMEOUT);
    let mut client = ServiceSessionClient::spawn(sess_cfg).unwrap();
    let mut session = client.open_session("hold-survival-owner").unwrap();

    let snap_bad = SessionProjectSnapshot::new(
        "h-bad",
        "ws",
        "main.at",
        CONFIG_ORDINARY,
        vec![
            SessionSourceFile::new("main.at", 1, 1, MAIN_GOOD),
            SessionSourceFile::new("util.at", 1, 1, UTIL_BAD),
        ],
    );
    let out_bad = client.check(&mut session, &snap_bad).unwrap();
    assert!(matches!(out_bad, CheckOutcome::Published(_)));
    let hold_old = client.hold(&session).unwrap();
    let hold_old_clone = hold_old.clone();
    assert_eq!(hold_old.local_owner_count(), 2);

    // Replace session current with clean v2 -> old hold MUST remain readable!
    let snap_clean = SessionProjectSnapshot::new(
        "h-clean",
        "ws",
        "main.at",
        CONFIG_ORDINARY,
        vec![
            SessionSourceFile::new("main.at", 1, 1, MAIN_GOOD),
            SessionSourceFile::new("util.at", 2, 1, UTIL_GOOD),
        ],
    );
    let out_clean = client.check(&mut session, &snap_clean).unwrap();
    assert!(matches!(out_clean, CheckOutcome::Published(_)));
    let env_old = client.read_hold(&hold_old).unwrap();
    assert_eq!(env_old.diagnostics.len(), 1);
    assert_eq!(env_old.diagnostics[0].file_id.as_deref(), Some("util.at"));
    assert_eq!(
        env_old.diagnostics[0].span,
        Some(ByteSpan { start: 28, end: 34 })
    );
    assert_eq!(env_old.diagnostics[0].slice.as_deref(), Some("nosuch"));

    // Close session -> old hold STILL survives read-only!
    client.close_session(&mut session).unwrap();
    let env_after_close = client.read_hold(&hold_old).unwrap();
    assert_eq!(env_after_close.diagnostics.len(), 1);
    assert_eq!(
        env_after_close.diagnostics[0].slice.as_deref(),
        Some("nosuch")
    );

    // Release first local owner -> 0 remote ops, still readable!
    assert_eq!(
        hold_old.release().unwrap(),
        ReleaseOutcome::LocalOwnerReleased {
            remaining_local_owners: 1
        }
    );
    let env_last_owner = client.read_hold(&hold_old_clone).unwrap();
    assert_eq!(env_last_owner.diagnostics.len(), 1);
    assert_eq!(
        env_last_owner.diagnostics[0].slice.as_deref(),
        Some("nosuch")
    );

    // Final release -> remote released, stats drop to all zeroes!
    assert!(matches!(
        hold_old_clone.release().unwrap(),
        ReleaseOutcome::RemoteReleased { .. }
    ));
    let final_stats = client.stats().unwrap();
    assert!(
        final_stats.is_zero_resources(),
        "expected zero stats after final release: {final_stats:?}"
    );
    let report = client.shutdown();
    assert_eq!(report.exit_code, Some(0));
    let _ = std::fs::remove_dir_all(&hold_snap_dir);

    eprintln!(
        "v03_old_hold_read_only_survival_across_replace_and_close: {:.3}s",
        started.elapsed().as_secs_f64()
    );
}

// ---------------------------------------------------------------------------
// V-03 / AC-03: Timeout injection, service exit/crash, reconnect invalidation & shutdown
// ---------------------------------------------------------------------------

#[tokio::test]
async fn v03_timeout_crash_reconnect_invalidation_and_process_tree_reap() {
    let started = Instant::now();
    let Some(prep) = prepared_m6_or_skip() else {
        return;
    };

    let ws = TempWorkspace::new("ui-294-v03-faults");
    let main_path = ws.write("main.at", MAIN_GOOD);
    let util_path = ws.write("util.at", UTIL_GOOD);
    let main_uri = file_uri(&main_path);
    let util_uri = file_uri(&util_path);
    let snap_base = ws.snap_base();
    let flag = ws.group.join("relay-flag");
    let gc_pid_file = ws.group.join("gc-pid");
    let relay = ws.group.join("relay-m5ps");
    write_relay_wrapper(&prep.m5ps_tool, &flag, &gc_pid_file, &relay);

    let mut cmd = m5_command(&relay, &prep.m5ps_ord, &snap_base);
    cmd.env("AUTO_LSP_M5_PROJECT_SESSION_TIMEOUT_MS", "900");
    let mut cli = LspCli::spawn(cmd).unwrap();
    let lsp_pid = cli.child.id().unwrap();
    cli.initialize(Some(file_uri(ws.root()))).await.unwrap();

    // 1) Establish visible bad diagnostic on v1 (conn_gen #1)
    let m1 = cli.seen.len();
    cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
        .await
        .unwrap();
    cli.notify("textDocument/didOpen", open_params(&util_uri, 1, UTIL_BAD))
        .await
        .unwrap();
    cli.wait_for_publishes(m1, &[(&main_uri, 1), (&util_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("initial bad diag");
    let w1 = applied_witnesses(&cli.seen, m1).pop().unwrap();
    let pids_1 = find_service_pids(lsp_pid);
    assert!(!pids_1.is_empty());

    // 2) Inject timeout (hang + grandchild sleep 30) -> Blocked, reaped, last_good kept!
    std::fs::write(&flag, "hang").unwrap();
    let m_hang = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&util_uri, 2, UTIL_GOOD),
    )
    .await
    .unwrap();
    cli.wait_for_show_message(m_hang, "m5.service/blocked", SHOW_WAIT)
        .await
        .expect("blocked timeout reported");
    assert!(
        !cli.any_publish_since(m_hang),
        "timeout must retain last good diagnostics"
    );
    // Verify BOTH relay/service AND grandchild sleep 30 were reaped!
    for &p in &pids_1 {
        assert!(
            wait_pid_dead(p, Duration::from_secs(2)),
            "pid {p} must be reaped"
        );
    }
    if let Ok(raw_gc) = std::fs::read_to_string(&gc_pid_file) {
        if let Ok(gcpid) = raw_gc.trim().parse::<u32>() {
            assert!(
                wait_pid_dead(gcpid, Duration::from_secs(2)),
                "grandchild sleep pid {gcpid} must be reaped"
            );
        }
    }

    // 3) Disarm hang -> next edit reconnects with strictly newer conn_gen and publishes!
    let _ = std::fs::remove_file(&flag);
    let m_rec1 = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&util_uri, 3, UTIL_BAD),
    )
    .await
    .unwrap();
    cli.wait_for_publishes(m_rec1, &[(&util_uri, 3), (&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("reconnect after timeout");
    let w2 = applied_witnesses(&cli.seen, m_rec1).pop().unwrap();
    assert!(
        w2.conn_gen > w1.conn_gen,
        "reconnect must advance conn_gen: {} -> {}",
        w1.conn_gen,
        w2.conn_gen
    );
    let logs_rec1 = extract_log_messages(&cli.seen, m_rec1);
    assert!(
        logs_rec1
            .iter()
            .any(|l| l.contains("m5-project-session: reconnected ")),
        "expected reconnect log: {logs_rec1:#?}"
    );
    let pids_2 = find_service_pids(lsp_pid);
    assert!(!pids_2.is_empty());

    // 4) Kill service externally (crash/disconnect injection) -> Disconnected, last_good kept!
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    for &p in &pids_2 {
        unsafe {
            let _ = kill(p as i32, 9);
        }
    }
    for &p in &pids_2 {
        assert!(wait_pid_terminated_or_zombie(p, Duration::from_secs(2)));
    }

    let m_crash = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&util_uri, 4, UTIL_GOOD),
    )
    .await
    .unwrap();
    cli.wait_for_show_message(m_crash, "m5.service/disconnected", SHOW_WAIT)
        .await
        .expect("disconnected reported after kill");
    assert!(
        !cli.any_publish_since(m_crash),
        "disconnect must preserve previous diagnostics"
    );
    // Once disconnected is detected, the zombie/process tree must be completely reaped!
    for &p in &pids_2 {
        assert!(
            wait_pid_dead(p, Duration::from_secs(2)),
            "killed pid {p} must be reaped after disconnect detection"
        );
    }

    // 5) Next edit reconnects again (conn_gen #3) and clears diagnostics!
    let m_rec2 = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&util_uri, 5, UTIL_GOOD),
    )
    .await
    .unwrap();
    cli.wait_for_publishes(m_rec2, &[(&util_uri, 5), (&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("reconnect after crash");
    assert!(diagnostics_of(cli.publishes_since(&util_uri, m_rec2).last().unwrap()).is_empty());
    let w3 = applied_witnesses(&cli.seen, m_rec2).pop().unwrap();
    assert!(w3.conn_gen > w2.conn_gen);

    // 6) Kill again right before shutdown to verify disconnected-path shutdown reaps cleanly
    let pids_3 = find_service_pids(lsp_pid);
    for &p in &pids_3 {
        unsafe {
            let _ = kill(p as i32, 9);
        }
    }
    for &p in &pids_3 {
        assert!(wait_pid_terminated_or_zombie(p, Duration::from_secs(2)));
    }
    // Trigger one check so manager transitions to Disconnected before shutdown
    let m_pre_sd = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&util_uri, 6, UTIL_BAD),
    )
    .await
    .unwrap();
    cli.wait_for_show_message(m_pre_sd, "m5.service/disconnected", SHOW_WAIT)
        .await
        .expect("disconnected before shutdown");
    for &p in &pids_3 {
        assert!(wait_pid_dead(p, Duration::from_secs(2)));
    }

    let sm = cli.seen.len();
    shutdown_and_drain(&mut cli)
        .await
        .expect("disconnected shutdown");
    let sd_logs = extract_log_messages(&cli.seen, sm);
    assert!(
        sd_logs
            .iter()
            .any(|l| l.starts_with("m5-project-session: shutdown ")
                && l.contains("responsive=false")),
        "expected disconnected shutdown record: {sd_logs:#?}"
    );
    assert!(
        descendant_pids(lsp_pid).is_empty(),
        "zero lingering child processes"
    );
    assert_snap_base_empty(&snap_base);

    // Also verify explicit reconnect invalidation on M5SessionManager
    let mgr_snap = ws.group.join("mgr-reconn");
    let cfg = M5Config {
        tool: prep.m5ps_tool.clone(),
        frontend: prep.m5ps_ord.dir.clone(),
        expected_identity: prep.m5ps_ord.identity.clone(),
        config: CONFIG_ORDINARY.into(),
        snap_root: Some(mgr_snap.clone()),
        timeout: DEFAULT_CHECK_TIMEOUT,
    };
    let key = ConnectionKey::new(ws.root().to_path_buf(), &cfg);
    let mut mgr = M5SessionManager::new();
    let s1 = mgr
        .ensure_connected(&key, "ws", &cfg, &prep.m5ps_ord)
        .unwrap();
    assert!(s1.invalidation.is_valid());
    assert_eq!(mgr.health(&key), Some(&ServiceHealth::Responsive));
    let s2 = mgr
        .invalidate_and_reconnect(&key, "ws", &cfg, &prep.m5ps_ord)
        .unwrap();
    assert!(
        !s1.invalidation.is_valid(),
        "old invalidation signal must flip invalid on reconnect"
    );
    assert!(s2.invalidation.is_valid());
    assert!(s2.connection_gen > s1.connection_gen);
    let sums = mgr.shutdown_all();
    assert!(sums[0].final_stats.unwrap().is_zero_resources());
    assert_snap_base_empty(&mgr_snap);

    eprintln!(
        "v03_timeout_crash_reconnect_invalidation_and_process_tree_reap: {:.3}s (conn_gens={},{},{})",
        started.elapsed().as_secs_f64(),
        w1.conn_gen,
        w2.conn_gen,
        w3.conn_gen
    );
}

// ---------------------------------------------------------------------------
// V-04 / AC-04: Mutual exclusion, missing/bad config, index & completion no session
// ---------------------------------------------------------------------------

#[tokio::test]
async fn v04_config_mutual_exclusion_missing_fields_and_index_completion_no_session() {
    let started = Instant::now();
    let Some(prep) = prepared_m6_or_skip() else {
        return;
    };

    let ws = TempWorkspace::new("ui-294-v04-cfg");
    let main_path = ws.write("main.at", MAIN_GOOD);
    let util_path = ws.write("util.at", UTIL_GOOD);
    let main_uri = file_uri(&main_path);
    let util_uri = file_uri(&util_path);
    let root_uri = file_uri(ws.root());

    // Sentinel executable that records if it was EVER launched
    let sentinel_hit = ws.group.join("sentinel-hit");
    let sentinel = ws.group.join("sentinel-tool");
    std::fs::write(
        &sentinel,
        format!(
            "#!/bin/sh\necho HIT > {}\nexit 99\n",
            sentinel_hit.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&sentinel, std::fs::Permissions::from_mode(0o755)).unwrap();

    // (A) BOTH M4 and M5 configured simultaneously -> m5.config/conflict, 0 subprocesses, no fallback
    {
        let mut cmd = m5_command(&sentinel, &prep.m5ps_ord, &ws.group.join("s-conflict"));
        cmd.env("AUTO_LSP_M4_PROJECT_CHECK_TOOL", &sentinel)
            .env("AUTO_LSP_M4_PROJECT_CHECK_FRONTEND", &prep.m4pc_ord.dir)
            .env(
                "AUTO_LSP_M4_PROJECT_CHECK_IDENTITY",
                &prep.m4pc_ord.identity,
            )
            .env("AUTO_LSP_M4_PROJECT_CHECK_CONFIG", CONFIG_ORDINARY);
        let mut cli = LspCli::spawn(cmd).unwrap();
        let mark = cli.seen.len();
        cli.initialize(Some(root_uri.clone())).await.unwrap();
        cli.wait_for_show_message(mark, "m5.config/conflict", SHOW_WAIT)
            .await
            .expect("conflict reported");
        let open_mark = cli.seen.len();
        cli.notify("textDocument/didOpen", open_params(&util_uri, 1, UTIL_BAD))
            .await
            .unwrap();
        cli.settle(Duration::from_millis(250)).await.unwrap();
        assert!(
            !cli.any_publish_since(open_mark),
            "conflict must not publish or fallback"
        );
        assert!(
            !sentinel_hit.exists(),
            "conflict must never launch either tool"
        );

        // Index (documentSymbol) & completion STILL work and launch ZERO sessions!
        let syms = cli
            .request(
                "textDocument/documentSymbol",
                json!({ "textDocument": { "uri": util_uri } }),
            )
            .await
            .unwrap();
        assert!(syms.get("result").is_some());
        let comp = cli
            .request(
                "textDocument/completion",
                json!({
                    "textDocument": { "uri": util_uri },
                    "position": { "line": 0, "character": 5 }
                }),
            )
            .await
            .unwrap();
        assert!(comp.get("result").is_some());
        assert!(
            !sentinel_hit.exists(),
            "index/completion must never launch M5 tool"
        );
        cli.shutdown().await.unwrap();
    }

    // (B) Missing M5 fields -> m5.config/incomplete, no fallback, 0 subprocesses
    {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_auto-lsp"));
        clear_aace_env(&mut cmd);
        cmd.env("AUTO_LSP_M5_PROJECT_SESSION_TOOL", &sentinel);
        let mut cli = LspCli::spawn(cmd).unwrap();
        let mark = cli.seen.len();
        cli.initialize(Some(root_uri.clone())).await.unwrap();
        cli.wait_for_show_message(mark, "m5.config/incomplete", SHOW_WAIT)
            .await
            .expect("incomplete reported");
        let om = cli.seen.len();
        cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
            .await
            .unwrap();
        cli.settle(Duration::from_millis(250)).await.unwrap();
        assert!(!cli.any_publish_since(om));
        assert!(!sentinel_hit.exists());
        cli.shutdown().await.unwrap();
    }

    // (C) Config mismatch (ordinary frontend paired with component config) -> m5.config/frontend-config-mismatch
    {
        let mut cmd = m5_command(&sentinel, &prep.m5ps_ord, &ws.group.join("s-cfgmis"));
        cmd.env("AUTO_LSP_M5_PROJECT_SESSION_CONFIG", CONFIG_COMPONENT);
        let mut cli = LspCli::spawn(cmd).unwrap();
        let mark = cli.seen.len();
        cli.initialize(Some(root_uri.clone())).await.unwrap();
        cli.wait_for_show_message(mark, "m5.config/frontend-config-mismatch", SHOW_WAIT)
            .await
            .expect("config mismatch reported");
        let om = cli.seen.len();
        cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
            .await
            .unwrap();
        cli.settle(Duration::from_millis(250)).await.unwrap();
        assert!(!cli.any_publish_since(om));
        assert!(!sentinel_hit.exists());
        cli.shutdown().await.unwrap();
    }

    // (D) Live real M5 session: completion, documentSymbol, workspace/symbol, hover do NOT spawn extra sessions or bump executed!
    {
        let snap_base = ws.snap_base();
        let mut cli =
            LspCli::spawn(m5_command(&prep.m5ps_tool, &prep.m5ps_ord, &snap_base)).unwrap();
        let lsp_pid = cli.child.id().unwrap();
        cli.initialize(Some(root_uri)).await.unwrap();
        let m1 = cli.seen.len();
        cli.notify("textDocument/didOpen", open_params(&util_uri, 1, UTIL_GOOD))
            .await
            .unwrap();
        cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
            .await
            .unwrap();
        cli.wait_for_publishes(m1, &[(&main_uri, 1), (&util_uri, 1)], PUBLISH_WAIT)
            .await
            .expect("live open");
        let pids_before = find_service_pids(lsp_pid);
        assert_eq!(pids_before.len(), 1);
        let w_before = applied_witnesses(&cli.seen, m1).pop().unwrap();

        let after_mark = cli.seen.len();
        let _ = cli
            .request(
                "textDocument/completion",
                json!({
                    "textDocument": { "uri": main_uri },
                    "position": { "line": 1, "character": 24 }
                }),
            )
            .await
            .unwrap();
        let _ = cli
            .request(
                "textDocument/documentSymbol",
                json!({ "textDocument": { "uri": main_uri } }),
            )
            .await
            .unwrap();
        let _ = cli
            .request("workspace/symbol", json!({ "query": "hello" }))
            .await
            .unwrap();
        let _ = cli
            .request(
                "textDocument/hover",
                json!({
                    "textDocument": { "uri": main_uri },
                    "position": { "line": 1, "character": 25 }
                }),
            )
            .await
            .unwrap();
        cli.settle(Duration::from_millis(150)).await.unwrap();
        assert_eq!(
            find_service_pids(lsp_pid),
            pids_before,
            "index/completion/hover must not spawn any session process"
        );
        assert!(
            applied_witnesses(&cli.seen, after_mark).is_empty(),
            "index/completion/hover must not trigger any M5 check (before={w_before:?})"
        );

        cli.shutdown().await.unwrap();
        assert!(wait_pid_dead(pids_before[0], Duration::from_secs(2)));
        assert_snap_base_empty(&snap_base);
    }

    eprintln!(
        "v04_config_mutual_exclusion_missing_fields_and_index_completion_no_session: {:.3}s",
        started.elapsed().as_secs_f64()
    );
}
