//! PLAN-289: real-process acceptance for the explicit M4 AACE LSP diagnostics
//! backend (`m4-project-check`, PLAN-1440).
//!
//! Real AACE cases are explicitly enabled with `M4_AACE_LSP=1`; once enabled,
//! missing or stale preparation is a named failure, never a silent skip. When
//! not enabled those cases print `SKIP` and leave the default product tests
//! independent of development tools, matching the plan's preparation gate.
//!
//! Explicit preparation variables:
//! - `M4PC_TOOL`      absolute path to the built `m4-project-check`
//! - `M4PC_FRONTEND`  absolute path to a `m4-project-check prepare` directory
//! - `M4PC_IDENTITY`  the externally recorded 64-character blake3 identity
//! - `M4PC_CONFIG`    optional config key (default `rules-v1`)
//!
//! Normal AACE paths use the REAL tool and prepared generated package. Script
//! wrappers are used only for injected negative frames/failures, as the plan
//! requires.

#![cfg(unix)]

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use auto_lsp::diagnostics::DocumentSnapshot;
use auto_lsp::m4_project::{admit_delivery, M4Admission, M4Request, ProjectSnapshot};
use serde_json::{json, Value};
use support::{
    assert_only_aace_sources, assert_snap_base_empty, change_params, close_params, diagnostics_of,
    file_uri, open_params, position_oracle, range_slice, real_command, version_of, LspCli,
    Prepared, TempWorkspace, READ_TIMEOUT,
};
use tokio::process::Command;
use tokio::time::timeout;

const PUBLISH_WAIT: Duration = Duration::from_secs(8);

const MAIN_GOOD: &str = "use ws.util.hello\nfn main() int { return hello() }\n";
const UTIL_GOOD: &str = "pub fn hello() int { return 1 }\n";
const UTIL_BAD: &str = "pub fn hello() int { return nosuch }\n";
const UTIL_CJK: &str = "// 中文 😀\r\npub fn hello() int { return nosuch }\r\n";
const FSTR_BAD: &str = "fn main() int { let s = f\"abc ${1 + 2\" }";

fn prepared_or_skip() -> Option<Prepared> {
    support::prepared_or_skip("rules-v1")
}

#[tokio::test]
async fn m4_lsp_real_unsaved_dependency_and_repair() {
    let started = Instant::now();
    let Some(prepared) = prepared_or_skip() else {
        return;
    };
    let workspace = TempWorkspace::new("ui-289-lsp");
    let main_path = workspace.write("main.at", MAIN_GOOD);
    let util_path = workspace.write("util.at", UTIL_GOOD);
    let main_uri = file_uri(&main_path);
    let util_uri = file_uri(&util_path);
    let root_uri = file_uri(workspace.root());
    let snap_base = workspace.snap_base();

    let mut cli = LspCli::spawn(real_command(&prepared, &snap_base)).expect("spawn auto-lsp");
    cli.initialize(Some(root_uri)).await.expect("initialize");

    let mark = cli.seen.len();
    cli.notify("textDocument/didOpen", open_params(&util_uri, 1, UTIL_GOOD))
        .await
        .expect("open util");
    cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
        .await
        .expect("open main");
    cli.notify(
        "textDocument/didChange",
        change_params(&util_uri, 2, UTIL_BAD),
    )
    .await
    .expect("unsaved dependency edit");
    cli.wait_for_publishes(mark, &[(&util_uri, 2), (&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("diagnostics for the unsaved dependency edit");

    let util_publishes = cli.publishes_since(&util_uri, mark);
    let util_last = util_publishes.last().expect("util publish");
    assert_eq!(version_of(util_last), Some(2));
    let diagnostics = diagnostics_of(util_last);
    assert!(!diagnostics.is_empty());
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic["source"].as_str(), Some("aace"));
    assert_eq!(diagnostic["code"].as_str(), Some("bind.unresolved"));
    assert_eq!(
        range_slice(UTIL_BAD, &diagnostic["range"]),
        "nosuch",
        "range must point at the original token in util.at: {diagnostic}"
    );
    let main_publishes = cli.publishes_since(&main_uri, mark);
    let main_last = main_publishes.last().expect("main publish");
    assert_eq!(version_of(main_last), Some(1));
    assert!(
        diagnostics_of(main_last).is_empty(),
        "clean main.at clears: {main_last}"
    );
    assert_only_aace_sources(&cli.seen);
    assert_eq!(std::fs::read_to_string(&main_path).unwrap(), MAIN_GOOD);
    assert_eq!(std::fs::read_to_string(&util_path).unwrap(), UTIL_GOOD);
    assert_snap_base_empty(&snap_base);

    // Repair: return 1 clears util and publishes empty for both affected docs.
    let mark = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&util_uri, 3, UTIL_GOOD),
    )
    .await
    .expect("repair util");
    cli.wait_for_publishes(mark, &[(&util_uri, 3), (&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("empty publish after repair");
    let util_publishes = cli.publishes_since(&util_uri, mark);
    let util_last = util_publishes.last().expect("util repaired publish");
    assert_eq!(version_of(util_last), Some(3));
    assert!(
        diagnostics_of(util_last).is_empty(),
        "repair must clear util diagnostics: {util_last}"
    );
    let main_publishes = cli.publishes_since(&main_uri, mark);
    let main_last = main_publishes.last().expect("main repaired publish");
    assert_eq!(version_of(main_last), Some(1));
    assert!(diagnostics_of(main_last).is_empty());
    assert_only_aace_sources(&cli.seen);
    assert_eq!(std::fs::read_to_string(&main_path).unwrap(), MAIN_GOOD);
    assert_eq!(std::fs::read_to_string(&util_path).unwrap(), UTIL_GOOD);
    assert_snap_base_empty(&snap_base);

    // Closing the dependency does not publish or clear on its own.
    let mark = cli.seen.len();
    cli.notify("textDocument/didClose", close_params(&util_uri))
        .await
        .expect("close util");
    cli.settle(Duration::from_millis(200))
        .await
        .expect("settle close");
    assert!(
        cli.publishes_since(&util_uri, mark).is_empty(),
        "didClose alone must not publish or clear: {:?}",
        &cli.seen[mark..]
    );
    cli.shutdown().await.expect("shutdown");
    assert_snap_base_empty(&snap_base);

    let elapsed = started.elapsed();
    eprintln!(
        "m4_lsp_real_unsaved_dependency_and_repair: {:.0}ms",
        elapsed.as_secs_f64() * 1000.0
    );
    assert!(
        elapsed < Duration::from_secs(10),
        "real M4 repair case must stay under the 10s case gate, took {elapsed:?}"
    );
}

#[tokio::test]
async fn m4_lsp_real_utf16_crlf_emoji_range() {
    let started = Instant::now();
    let Some(prepared) = prepared_or_skip() else {
        return;
    };
    let workspace = TempWorkspace::new("ui-289-lsp");
    let main_path = workspace.write("main.at", MAIN_GOOD);
    let util_path = workspace.write("util.at", UTIL_GOOD);
    let main_uri = file_uri(&main_path);
    let util_uri = file_uri(&util_path);
    let root_uri = file_uri(workspace.root());
    let snap_base = workspace.snap_base();

    let mut cli = LspCli::spawn(real_command(&prepared, &snap_base)).expect("spawn auto-lsp");
    cli.initialize(Some(root_uri)).await.expect("initialize");
    let mark = cli.seen.len();
    cli.notify("textDocument/didOpen", open_params(&util_uri, 2, UTIL_CJK))
        .await
        .expect("open cjk util");
    cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
        .await
        .expect("open main");
    cli.wait_for_publishes(mark, &[(&util_uri, 2), (&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("cjk/crlf diagnostics");
    let util_publishes = cli.publishes_since(&util_uri, mark);
    let util_publish = util_publishes.last().expect("util publish");
    let diagnostics = diagnostics_of(util_publish);
    assert!(!diagnostics.is_empty());
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic["code"].as_str(), Some("bind.unresolved"));
    assert_eq!(
        range_slice(UTIL_CJK, &diagnostic["range"]),
        "nosuch",
        "CRLF/CJK/emoji range must select the original token: {diagnostic}"
    );
    let start = UTIL_CJK.find("nosuch").unwrap();
    let end = start + 6;
    let (sl, sc) = position_oracle(UTIL_CJK, start);
    let (el, ec) = position_oracle(UTIL_CJK, end);
    assert_eq!(
        (
            diagnostic["range"]["start"]["line"].as_u64(),
            diagnostic["range"]["start"]["character"].as_u64(),
            diagnostic["range"]["end"]["line"].as_u64(),
            diagnostic["range"]["end"]["character"].as_u64()
        ),
        (Some(sl), Some(sc), Some(el), Some(ec)),
        "UTF-16 positions must match the independent oracle: {diagnostic}"
    );
    assert_eq!((sl, sc, el, ec), (1, 28, 1, 34));
    assert_only_aace_sources(&cli.seen);
    cli.shutdown().await.expect("shutdown");
    assert_snap_base_empty(&snap_base);
    let elapsed = started.elapsed();
    eprintln!(
        "m4_lsp_real_utf16_crlf_emoji_range: {:.0}ms",
        elapsed.as_secs_f64() * 1000.0
    );
    assert!(elapsed < Duration::from_secs(10));
}

#[tokio::test]
async fn m4_lsp_real_eof_empty_range() {
    let started = Instant::now();
    let Some(prepared) = prepared_or_skip() else {
        return;
    };
    let workspace = TempWorkspace::new("ui-289-lsp");
    let main_path = workspace.write("main.at", FSTR_BAD);
    let main_uri = file_uri(&main_path);
    let root_uri = file_uri(workspace.root());
    let snap_base = workspace.snap_base();

    let mut cli = LspCli::spawn(real_command(&prepared, &snap_base)).expect("spawn auto-lsp");
    cli.initialize(Some(root_uri)).await.expect("initialize");
    let mark = cli.seen.len();
    cli.notify("textDocument/didOpen", open_params(&main_uri, 1, FSTR_BAD))
        .await
        .expect("open fstr bad");
    cli.wait_for_publishes(mark, &[(&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("EOF diagnostic");
    let main_publishes = cli.publishes_since(&main_uri, mark);
    let publish = main_publishes.last().expect("main publish");
    let diagnostics = diagnostics_of(publish);
    assert!(!diagnostics.is_empty());
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic["code"].as_str(), Some("source.fstr-syntax"));
    let (line, character) = position_oracle(FSTR_BAD, FSTR_BAD.len());
    assert_eq!(
        (
            diagnostic["range"]["start"]["line"].as_u64(),
            diagnostic["range"]["start"]["character"].as_u64(),
            diagnostic["range"]["end"]["line"].as_u64(),
            diagnostic["range"]["end"]["character"].as_u64()
        ),
        (Some(line), Some(character), Some(line), Some(character)),
        "EOF empty range must stay at the exact document end: {diagnostic}"
    );
    assert_eq!(range_slice(FSTR_BAD, &diagnostic["range"]), "");
    assert_only_aace_sources(&cli.seen);
    cli.shutdown().await.expect("shutdown");
    assert_snap_base_empty(&snap_base);
    let elapsed = started.elapsed();
    eprintln!(
        "m4_lsp_real_eof_empty_range: {:.0}ms",
        elapsed.as_secs_f64() * 1000.0
    );
    assert!(elapsed < Duration::from_secs(10));
}

#[cfg(unix)]
fn write_wrapper(prepared: &Prepared, flag: &Path, path: &Path) {
    let script = format!(
        r#"#!/bin/sh
flag="{flag}"
real="{real}"
if [ ! -f "$flag" ]; then
  exec "$real" "$@"
fi
mode=$(cat "$flag")
empty="af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"
case "$mode" in
  failed)
    printf 'M4PC/1 failed check-error 0 %s\nM4PC/1 end af1349b9f5f9a1a6\n' "$empty"
    exit 3
    ;;
  rejected)
    printf 'M4PC/1 rejected frontend-unknown 0 %s\nM4PC/1 end af1349b9f5f9a1a6\n' "$empty"
    exit 2
    ;;
  exit-mismatch)
    printf 'M4PC/1 failed check-error 0 %s\nM4PC/1 end af1349b9f5f9a1a6\n' "$empty"
    exit 0
    ;;
  bad-frame)
    printf 'M4PC/2 ok publish 0 %s\n' "$empty"
    exit 0
    ;;
  truncated)
    printf 'M4PC/1 ok publish 100 %s\nM4PC/1 end af1349b9f5f9a1a6\n' "$empty"
    exit 0
    ;;
  *) exit 99 ;;
esac
"#,
        flag = flag.display(),
        real = prepared.tool.display()
    );
    std::fs::write(path, script).expect("write wrapper tool");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .expect("chmod wrapper tool");
}

#[tokio::test]
async fn m4_lsp_injected_failures_preserve_previous_diagnostics() {
    let started = Instant::now();
    let Some(prepared) = prepared_or_skip() else {
        return;
    };
    let workspace = TempWorkspace::new("ui-289-lsp");
    let main_path = workspace.write("main.at", MAIN_GOOD);
    let util_path = workspace.write("util.at", UTIL_GOOD);
    let main_uri = file_uri(&main_path);
    let util_uri = file_uri(&util_path);
    let root_uri = file_uri(workspace.root());
    let snap_base = workspace.snap_base();
    let flag = workspace.group.join("inject-mode");
    let wrapper = workspace.group.join("wrapper-m4-project-check");
    write_wrapper(&prepared, &flag, &wrapper);

    let mut command = real_command(&prepared, &snap_base);
    command.env("AUTO_LSP_M4_PROJECT_CHECK_TOOL", &wrapper);
    let mut cli = LspCli::spawn(command).expect("spawn auto-lsp");
    cli.initialize(Some(root_uri)).await.expect("initialize");

    let mark = cli.seen.len();
    cli.notify("textDocument/didOpen", open_params(&util_uri, 1, UTIL_GOOD))
        .await
        .expect("open util");
    cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
        .await
        .expect("open main");
    cli.notify(
        "textDocument/didChange",
        change_params(&util_uri, 2, UTIL_BAD),
    )
    .await
    .expect("bad dependency through real tool");
    cli.wait_for_publishes(mark, &[(&util_uri, 2), (&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("initial visible diagnostics");
    let initial_publishes = cli.publishes_since(&util_uri, mark);
    let initial = initial_publishes.last().expect("initial util publish");
    assert_eq!(version_of(initial), Some(2));
    assert!(!diagnostics_of(initial).is_empty());

    let cases = [
        ("failed", "m4.tool/failed"),
        ("exit-mismatch", "exit-mismatch"),
        ("rejected", "m4.tool/rejected"),
        ("bad-frame", "bad-header"),
        ("truncated", "truncated"),
    ];
    for (index, (mode, expected_text)) in cases.iter().enumerate() {
        std::fs::write(&flag, mode).expect("set wrapper mode");
        let version = 3 + index as i64;
        let mark = cli.seen.len();
        cli.notify(
            "textDocument/didChange",
            change_params(&util_uri, version, UTIL_BAD),
        )
        .await
        .expect("trigger injected failure");
        cli.wait_for_show_message(mark, expected_text, Duration::from_secs(3))
            .await
            .unwrap_or_else(|err| panic!("mode {mode}: {err}"));
        assert!(
            cli.publishes_since(&util_uri, mark).is_empty()
                && cli.publishes_since(&main_uri, mark).is_empty(),
            "mode {mode} must neither publish nor clear: {:?}",
            &cli.seen[mark..]
        );
        let preserved_publishes = cli.publishes_since(&util_uri, 0);
        let preserved = preserved_publishes
            .last()
            .expect("original diagnostic still published");
        assert_eq!(
            version_of(preserved),
            Some(2),
            "mode {mode} kept old version"
        );
        assert!(
            !diagnostics_of(preserved).is_empty(),
            "mode {mode} kept the visible diagnostic"
        );
    }

    assert_eq!(std::fs::read_to_string(&main_path).unwrap(), MAIN_GOOD);
    assert_eq!(std::fs::read_to_string(&util_path).unwrap(), UTIL_GOOD);
    assert_snap_base_empty(&snap_base);
    cli.shutdown().await.expect("shutdown");
    assert_snap_base_empty(&snap_base);
    let elapsed = started.elapsed();
    eprintln!(
        "m4_lsp_injected_failures_preserve_previous_diagnostics: {:.0}ms",
        elapsed.as_secs_f64() * 1000.0
    );
    assert!(
        elapsed < Duration::from_secs(10),
        "injected-failure case must stay under 10s, took {elapsed:?}"
    );
}

#[tokio::test]
async fn m4_lsp_invalid_config_reports_and_never_falls_back() {
    let started = Instant::now();
    let workspace = TempWorkspace::new("ui-289-lsp");
    let main_path = workspace.write("main.at", MAIN_GOOD);
    let main_uri = file_uri(&main_path);
    let root_uri = file_uri(workspace.root());
    let snap_base = workspace.snap_base();

    // Complete frontend directory + identity, but the configured tool is absent.
    let frontend = workspace.group.join("frontend");
    std::fs::create_dir_all(&frontend).unwrap();
    let identity = "a".repeat(64);
    std::fs::write(frontend.join("IDENTITY"), format!("{identity}\n")).unwrap();
    std::fs::write(frontend.join("MANIFEST"), "manifest").unwrap();
    std::fs::write(frontend.join("units.bin"), "units").unwrap();
    let missing_tool = workspace.group.join("no-such-m4-project-check");

    let mut command = Command::new(env!("CARGO_BIN_EXE_auto-lsp"));
    command
        .env("AUTO_LSP_M4_PROJECT_CHECK_TOOL", &missing_tool)
        .env("AUTO_LSP_M4_PROJECT_CHECK_FRONTEND", &frontend)
        .env("AUTO_LSP_M4_PROJECT_CHECK_IDENTITY", &identity)
        .env("AUTO_LSP_M4_PROJECT_CHECK_CONFIG", "rules-v1")
        .env("AUTO_LSP_M4_PROJECT_CHECK_SNAP_ROOT", &snap_base);
    let mut cli = LspCli::spawn(command).expect("spawn auto-lsp");

    let mark = cli.seen.len();
    cli.initialize(Some(root_uri)).await.expect("initialize");
    cli.wait_for_show_message(mark, "m4.config/tool-missing", Duration::from_secs(3))
        .await
        .expect("missing tool must be reported");
    let mark = cli.seen.len();
    cli.notify("textDocument/didOpen", open_params(&main_uri, 1, UTIL_BAD))
        .await
        .expect("open document with invalid selection");
    cli.settle(Duration::from_millis(300))
        .await
        .expect("settle invalid selection");
    assert!(
        cli.seen[mark..]
            .iter()
            .all(|message| message.get("method").and_then(Value::as_str)
                != Some("textDocument/publishDiagnostics")),
        "invalid explicit selection must not fall back to RACE or publish: {:?}",
        &cli.seen[mark..]
    );
    cli.shutdown().await.expect("shutdown");
    let elapsed = started.elapsed();
    eprintln!(
        "m4_lsp_invalid_config_reports_and_never_falls_back: {:.0}ms",
        elapsed.as_secs_f64() * 1000.0
    );
}

// ---------------------------------------------------------------------------
// Pure protocol counterexamples (no process/tool needed)
// ---------------------------------------------------------------------------

static PURE_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn pure_snapshot(tag: &str, util_text: &str, util_version: i32) -> (PathBuf, ProjectSnapshot) {
    let stamp = PURE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let group =
        std::env::temp_dir().join(format!("ui-289-pure-{tag}-{}-{stamp}", std::process::id()));
    let root = group.join("ws");
    std::fs::create_dir_all(&root).unwrap();
    let docs = vec![
        DocumentSnapshot {
            uri: file_uri(&root.join("main.at")),
            version: 1,
            generation: 1,
            open_epoch: 1,
            content: MAIN_GOOD.to_string(),
        },
        DocumentSnapshot {
            uri: file_uri(&root.join("util.at")),
            version: util_version,
            generation: util_version as u64,
            open_epoch: util_version as u64,
            content: util_text.to_string(),
        },
    ];
    let snapshot = ProjectSnapshot::from_documents(
        &docs,
        Some(&root),
        &docs[0].uri,
        "rules-v1",
        &"a".repeat(64),
    )
    .expect("finite snapshot");
    (group, snapshot)
}

fn pure_frame(
    request: &M4Request,
    status: &str,
    located: &[(&str, &str, u64, u64, &str)],
    unlocated: &[(&str, &str, &str, &str)],
) -> Vec<u8> {
    fn escape(text: &str) -> String {
        text.replace('\\', "\\\\")
            .replace('\t', "\\t")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
    }
    let snapshot = &request.snapshot;
    let mut payload = String::from("M4PC-AUTO/1\n");
    payload.push_str(&format!("request\t{}\n", request.id));
    payload.push_str(&format!("package\t{}\n", snapshot.package));
    payload.push_str(&format!("entry\t{}\n", snapshot.entry));
    payload.push_str(&format!("config\t{}\n", snapshot.config));
    payload.push_str(&format!("frontend\t{}\n", snapshot.frontend));
    payload.push_str(&format!("documents\t{}\n", "1".repeat(64)));
    payload.push_str(&format!("snapshot\t{}\n", "2".repeat(64)));
    payload.push_str(&format!("status\t{status}\n"));
    payload.push_str(&format!(
        "outcome\t{}\n",
        if status == "publish" {
            "PUBLISH clean"
        } else {
            "CHECK bind -11 1"
        }
    ));
    payload.push_str(&format!("files\t{}\n", snapshot.docs.len()));
    for (i, doc) in snapshot.docs.iter().enumerate() {
        payload.push_str(&format!(
            "affect\t{}\t{}\t{}\t{}\n",
            i, doc.name, doc.version, doc.epoch
        ));
    }
    payload.push_str(&format!(
        "diagnostics\t{}\n",
        located.len() + unlocated.len()
    ));
    let mut index = 0usize;
    for (file, code, start, end, slice) in located {
        payload.push_str(&format!(
            "diag\t{}\tordinary\t{}\t{}\t{}..{}\t0\t-\t-..-\t{}\n",
            index,
            code,
            file,
            start,
            end,
            escape(slice)
        ));
        index += 1;
    }
    for (file, stage, code, reason) in unlocated {
        payload.push_str(&format!(
            "unloc\t{}\t{}\t{}\t{}\t{}\n",
            index, stage, code, reason, file
        ));
        index += 1;
    }
    payload.push_str(&format!("tool-sources\t{}\n", "3".repeat(64)));
    payload.push_str(&format!("frontend\t{}\n", snapshot.frontend));
    payload.push_str("elapsed-ms\t12\nsnapshot-dir\tremoved\n");
    let digest = blake3::hash(payload.as_bytes()).to_hex().to_string();
    let mut out = format!("M4PC/1 ok {status} {} {digest}\n", payload.len()).into_bytes();
    out.extend_from_slice(payload.as_bytes());
    out.extend_from_slice(format!("M4PC/1 end {}\n", &digest[..16]).as_bytes());
    out
}

#[test]
fn m4_lsp_unlocated_payload_never_fabricates_or_clears() {
    let (root, snapshot) = pure_snapshot("unloc", UTIL_BAD, 2);
    let request = M4Request::encode("req-unloc".to_string(), snapshot).expect("request");
    let frame = pure_frame(
        &request,
        "diagnostics",
        &[],
        &[("util.at", "ordinary", "bind.unresolved", "OWNER-MISMATCH")],
    );
    let admission = admit_delivery(
        &request,
        &frame,
        Some(0),
        false,
        Ok(&request.snapshot),
        Some(&"a".repeat(64)),
    );
    match admission {
        M4Admission::Applied(applied) => {
            assert_eq!(applied.unlocated.len(), 1);
            assert_eq!(applied.unlocated[0].file, "util.at");
            assert_eq!(applied.unlocated[0].reason, "OWNER-MISMATCH");
            assert!(
                applied
                    .publications
                    .iter()
                    .all(|p| !p.uri.ends_with("/util.at")),
                "unlocated-only util must not be given a fabricated position or cleared"
            );
            assert!(
                applied
                    .publications
                    .iter()
                    .any(|p| p.uri.ends_with("/main.at") && p.diagnostics.is_empty()),
                "the clean sibling is still cleared"
            );
        }
        other => panic!("expected Applied, got {other:?}"),
    }

    let bad_frame = pure_frame(
        &request,
        "diagnostics",
        &[],
        &[("?", "ordinary", "bind.unresolved", "UNKNOWN-FILE")],
    );
    match admit_delivery(
        &request,
        &bad_frame,
        Some(0),
        false,
        Ok(&request.snapshot),
        Some(&"a".repeat(64)),
    ) {
        M4Admission::Invalid(detail) => assert_eq!(detail, "unattributable-diagnostic"),
        other => panic!("expected refusal, got {other:?}"),
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn m4_lsp_late_old_result_is_refused_after_new_result() {
    let root_dir = std::env::temp_dir().join(format!("ui-289-pure-late-{}", std::process::id()));
    let root = root_dir.join("ws");
    std::fs::create_dir_all(&root).unwrap();
    let frontend = "a".repeat(64);
    let old_docs = vec![
        DocumentSnapshot {
            uri: file_uri(&root.join("main.at")),
            version: 1,
            generation: 1,
            open_epoch: 1,
            content: MAIN_GOOD.to_string(),
        },
        DocumentSnapshot {
            uri: file_uri(&root.join("util.at")),
            version: 2,
            generation: 2,
            open_epoch: 1,
            content: UTIL_BAD.to_string(),
        },
    ];
    let old_snapshot = ProjectSnapshot::from_documents(
        &old_docs,
        Some(&root),
        &old_docs[0].uri,
        "rules-v1",
        &frontend,
    )
    .unwrap();
    let old_request = M4Request::encode("req-old".to_string(), old_snapshot).unwrap();
    let old_start = UTIL_BAD.find("nosuch").unwrap() as u64;
    let old_frame = pure_frame(
        &old_request,
        "diagnostics",
        &[(
            "util.at",
            "bind.unresolved",
            old_start,
            old_start + 6,
            "nosuch",
        )],
        &[],
    );

    let new_docs = vec![
        DocumentSnapshot {
            uri: old_docs[0].uri.clone(),
            version: 1,
            generation: 3,
            open_epoch: 1,
            content: MAIN_GOOD.to_string(),
        },
        DocumentSnapshot {
            uri: old_docs[1].uri.clone(),
            version: 3,
            generation: 4,
            open_epoch: 1,
            content: UTIL_GOOD.to_string(),
        },
    ];
    let new_snapshot = ProjectSnapshot::from_documents(
        &new_docs,
        Some(&root),
        &new_docs[0].uri,
        "rules-v1",
        &frontend,
    )
    .unwrap();
    let new_request = M4Request::encode("req-new".to_string(), new_snapshot.clone()).unwrap();
    let new_frame = pure_frame(&new_request, "publish", &[], &[]);
    let applied = admit_delivery(
        &new_request,
        &new_frame,
        Some(0),
        false,
        Ok(&new_request.snapshot),
        Some(&frontend),
    );
    assert!(matches!(applied, M4Admission::Applied(_)));

    // The old response arrives AFTER the newer one: it must be refused and
    // must not resurrect the cleared diagnostic.
    let late = admit_delivery(
        &old_request,
        &old_frame,
        Some(0),
        false,
        Ok(&new_snapshot),
        Some(&frontend),
    );
    assert!(matches!(
        late,
        M4Admission::StaleEntry | M4Admission::DocumentsChanged
    ));
    let _ = std::fs::remove_dir_all(root_dir);
}

fn write_fake_environment(workspace: &TempWorkspace, script: &str) -> (PathBuf, PathBuf, String) {
    let frontend = workspace.group.join("frontend");
    std::fs::create_dir_all(&frontend).expect("create frontend");
    let identity = "a".repeat(64);
    std::fs::write(frontend.join("IDENTITY"), format!("{identity}\n")).expect("write identity");
    std::fs::write(frontend.join("MANIFEST"), "manifest").expect("write manifest");
    std::fs::write(frontend.join("units.bin"), "units").expect("write units");
    let tool = workspace.group.join("fake-m4-project-check");
    std::fs::write(&tool, script).expect("write fake tool");
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755))
        .expect("chmod fake tool");
    (tool, frontend, identity)
}

fn fake_command(tool: &Path, frontend: &Path, identity: &str, snap_base: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_auto-lsp"));
    command
        .env("AUTO_LSP_M4_PROJECT_CHECK_TOOL", tool)
        .env("AUTO_LSP_M4_PROJECT_CHECK_FRONTEND", frontend)
        .env("AUTO_LSP_M4_PROJECT_CHECK_IDENTITY", identity)
        .env("AUTO_LSP_M4_PROJECT_CHECK_CONFIG", "rules-v1")
        .env("AUTO_LSP_M4_PROJECT_CHECK_SNAP_ROOT", snap_base);
    command
}

async fn wait_for_pid(path: &Path, previous: Option<u32>, wait: Duration) -> u32 {
    let deadline = Instant::now() + wait;
    loop {
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Ok(pid) = text.trim().parse::<u32>() {
                if Some(pid) != previous {
                    return pid;
                }
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for child pid file {}",
            path.display()
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn process_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .arg("-0")
        .arg(pid.to_string())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

async fn wait_until_gone(pid: u32, base: &Path, wait: Duration) {
    let deadline = Instant::now() + wait;
    loop {
        let base_empty = !base.exists()
            || std::fs::read_dir(base)
                .map(|mut entries| entries.next().is_none())
                .unwrap_or(true);
        if !process_alive(pid) && base_empty {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "child pid {pid} or snapshot root {} did not clear",
            base.display()
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn m4_lsp_close_and_shutdown_cancel_inflight_children_and_clean_snapshots() {
    let started = Instant::now();
    let workspace = TempWorkspace::new("ui-289-lsp");
    let main_path = workspace.write("main.at", MAIN_GOOD);
    let main_uri = file_uri(&main_path);
    let root_uri = file_uri(workspace.root());
    let snap_base = workspace.snap_base();
    let pid_file = workspace.group.join("child.pid");
    let script = format!(
        "#!/bin/sh\necho $$ > \"{}\"\nexec sleep 30\n",
        pid_file.display()
    );
    let (tool, frontend, identity) = write_fake_environment(&workspace, &script);
    let mut cli = LspCli::spawn(fake_command(&tool, &frontend, &identity, &snap_base))
        .expect("spawn auto-lsp");
    cli.initialize(Some(root_uri)).await.expect("initialize");

    // Close while a check is in flight: cancel, kill, reap, clean snapshot.
    let mark = cli.seen.len();
    cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
        .await
        .expect("open before close");
    let pid1 = wait_for_pid(&pid_file, None, Duration::from_secs(2)).await;
    cli.notify("textDocument/didClose", close_params(&main_uri))
        .await
        .expect("close in-flight document");
    wait_until_gone(pid1, &snap_base, Duration::from_secs(2)).await;
    cli.settle(Duration::from_millis(150))
        .await
        .expect("settle close cancellation");
    assert!(
        cli.seen[mark..]
            .iter()
            .all(|message| message.get("method").and_then(Value::as_str)
                != Some("textDocument/publishDiagnostics")),
        "close-cancelled check must not publish or clear: {:?}",
        &cli.seen[mark..]
    );

    // Shutdown while a second check is in flight: wait for cancel/kill/reap and
    // the private snapshot cleanup before shutdown returns.
    cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
        .await
        .expect("reopen before shutdown");
    let pid2 = wait_for_pid(&pid_file, Some(pid1), Duration::from_secs(2)).await;
    let mark = cli.seen.len();
    cli.next_id += 1;
    let shutdown_id = cli.next_id;
    cli.send(&json!({"jsonrpc": "2.0", "id": shutdown_id, "method": "shutdown", "params": null}))
        .await
        .expect("send shutdown");
    let response = cli
        .wait_for_response(shutdown_id)
        .await
        .expect("shutdown response while check in flight");
    assert!(
        response.get("result").is_some(),
        "shutdown result: {response}"
    );
    wait_until_gone(pid2, &snap_base, Duration::from_secs(2)).await;
    assert!(
        cli.seen[mark..]
            .iter()
            .all(|message| message.get("method").and_then(Value::as_str)
                != Some("textDocument/publishDiagnostics")),
        "shutdown-cancelled check must not publish or clear: {:?}",
        &cli.seen[mark..]
    );
    cli.notify("exit", json!({})).await.expect("exit notify");
    let status = timeout(READ_TIMEOUT, cli.child.wait())
        .await
        .expect("server exits promptly")
        .expect("wait server");
    assert_eq!(status.code(), Some(0));
    assert_snap_base_empty(&snap_base);
    let elapsed = started.elapsed();
    eprintln!(
        "m4_lsp_close_and_shutdown_cancel_inflight_children_and_clean_snapshots: {:.0}ms",
        elapsed.as_secs_f64() * 1000.0
    );
    assert!(elapsed < Duration::from_secs(10));
}

#[tokio::test]
async fn m4_lsp_timeout_reports_and_never_publishes() {
    let started = Instant::now();
    let workspace = TempWorkspace::new("ui-289-lsp");
    let main_path = workspace.write("main.at", MAIN_GOOD);
    let main_uri = file_uri(&main_path);
    let root_uri = file_uri(workspace.root());
    let snap_base = workspace.snap_base();
    let pid_file = workspace.group.join("child.pid");
    let script = format!(
        "#!/bin/sh\necho $$ > \"{}\"\nexec sleep 30\n",
        pid_file.display()
    );
    let (tool, frontend, identity) = write_fake_environment(&workspace, &script);
    let mut command = fake_command(&tool, &frontend, &identity, &snap_base);
    // Negative test uses an explicit short deadline; production defaults to
    // 15 s for the real ~4.1 s check.
    command.env("AUTO_LSP_M4_PROJECT_CHECK_TIMEOUT_MS", "500");
    let mut cli = LspCli::spawn(command).expect("spawn auto-lsp");
    cli.initialize(Some(root_uri)).await.expect("initialize");
    let mark = cli.seen.len();
    cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
        .await
        .expect("open before timeout");
    let pid = wait_for_pid(&pid_file, None, Duration::from_secs(2)).await;
    cli.wait_for_show_message(mark, "m4.tool/timeout", Duration::from_secs(3))
        .await
        .expect("timeout must be reported by name");
    assert!(
        cli.seen[mark..]
            .iter()
            .all(|message| message.get("method").and_then(Value::as_str)
                != Some("textDocument/publishDiagnostics")),
        "timed-out check must not publish or clear: {:?}",
        &cli.seen[mark..]
    );
    wait_until_gone(pid, &snap_base, Duration::from_secs(2)).await;
    cli.shutdown().await.expect("shutdown");
    assert_snap_base_empty(&snap_base);
    let elapsed = started.elapsed();
    eprintln!(
        "m4_lsp_timeout_reports_and_never_publishes: {:.0}ms",
        elapsed.as_secs_f64() * 1000.0
    );
    assert!(elapsed < Duration::from_secs(10));
}

fn write_capture_wrapper(prepared: &Prepared, capture: &Path, path: &Path) {
    let script = format!(
        r#"#!/bin/sh
capture="{capture}"
real="{real}"
cat > "$capture"
"$real" "$@" < "$capture"
exit $?
"#,
        capture = capture.display(),
        real = prepared.tool.display()
    );
    std::fs::write(path, script).expect("write capture wrapper");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .expect("chmod capture wrapper");
}

#[tokio::test]
async fn m4_lsp_real_same_version_reopen_uses_new_epoch() {
    let started = Instant::now();
    let Some(prepared) = prepared_or_skip() else {
        return;
    };
    let workspace = TempWorkspace::new("ui-289-lsp");
    let main_path = workspace.write("main.at", MAIN_GOOD);
    let util_path = workspace.write("util.at", UTIL_GOOD);
    let main_uri = file_uri(&main_path);
    let util_uri = file_uri(&util_path);
    let root_uri = file_uri(workspace.root());
    let snap_base = workspace.snap_base();
    let capture = workspace.group.join("captured.request");
    let wrapper = workspace.group.join("capture-wrapper");
    write_capture_wrapper(&prepared, &capture, &wrapper);

    let mut command = real_command(&prepared, &snap_base);
    command.env("AUTO_LSP_M4_PROJECT_CHECK_TOOL", &wrapper);
    let mut cli = LspCli::spawn(command).expect("spawn auto-lsp");
    cli.initialize(Some(root_uri)).await.expect("initialize");

    let mark = cli.seen.len();
    cli.notify("textDocument/didOpen", open_params(&util_uri, 2, UTIL_BAD))
        .await
        .expect("open util bad");
    cli.notify("textDocument/didOpen", open_params(&main_uri, 1, MAIN_GOOD))
        .await
        .expect("open main");
    cli.wait_for_publishes(mark, &[(&util_uri, 2), (&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("initial bad diagnostics");
    let first_request = std::fs::read_to_string(&capture).expect("first captured request");
    assert!(
        first_request.contains("file\tutil.at\t2\t1\t"),
        "initial util request must carry version 2 and open epoch 1: {first_request}"
    );

    // Close and reopen the SAME file at the SAME version/content: only the
    // open epoch moves, so the receiver must still treat it as a new check.
    cli.notify("textDocument/didClose", close_params(&util_uri))
        .await
        .expect("close util");
    cli.settle(Duration::from_millis(150))
        .await
        .expect("settle close");
    let mark = cli.seen.len();
    cli.notify("textDocument/didOpen", open_params(&util_uri, 2, UTIL_BAD))
        .await
        .expect("reopen util same version");
    cli.wait_for_publishes(mark, &[(&util_uri, 2), (&main_uri, 1)], PUBLISH_WAIT)
        .await
        .expect("reopened same-version diagnostics");
    let util_publishes = cli.publishes_since(&util_uri, mark);
    let util_last = util_publishes.last().expect("reopened util publish");
    assert_eq!(version_of(util_last), Some(2));
    assert!(!diagnostics_of(util_last).is_empty());
    let second_request = std::fs::read_to_string(&capture).expect("second captured request");
    assert!(
        second_request.contains("file\tutil.at\t2\t2\t"),
        "reopen must carry version 2 and per-document open epoch 2: {second_request}"
    );
    assert!(
        second_request.contains("file\tmain.at\t1\t1\t"),
        "main's open epoch must not move when util is reopened: {second_request}"
    );
    assert_eq!(std::fs::read_to_string(&main_path).unwrap(), MAIN_GOOD);
    assert_eq!(std::fs::read_to_string(&util_path).unwrap(), UTIL_GOOD);
    cli.shutdown().await.expect("shutdown");
    assert_snap_base_empty(&snap_base);
    let elapsed = started.elapsed();
    eprintln!(
        "m4_lsp_real_same_version_reopen_uses_new_epoch: {:.0}ms",
        elapsed.as_secs_f64() * 1000.0
    );
    assert!(
        elapsed < Duration::from_secs(10),
        "same-version reopen case must stay under 10s, took {elapsed:?}"
    );
}
