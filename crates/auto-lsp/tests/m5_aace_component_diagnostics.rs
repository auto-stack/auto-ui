//! PLAN-292 (M5): permanent real-process LSP regression for component event
//! diagnostics (`rules-age-component-v1`, C4 / PLAN-1454 r3).
//!
//! Real AACE component cases are explicitly enabled with `M4_AACE_LSP=1`; once
//! enabled, missing, stale, or wrong-config preparation is a named failure,
//! never a silent skip. When `M4_AACE_LSP` is not set to `1`, real-tool cases
//! print `SKIP` and return so the default RACE test path stays independent of
//! development tools.
//!
//! Explicit preparation variables:
//! - `M4PC_TOOL`      absolute path to the built `m4-project-check`
//! - `M4PC_FRONTEND`  absolute path to a `m4-project-check prepare --config rules-age-component-v1` directory
//! - `M4PC_IDENTITY`  the externally recorded 64-character blake3 identity
//! - `M4PC_CONFIG`    `rules-age-component-v1` (default when omitted in this suite)

#![cfg(unix)]

mod support;

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use auto_lsp::diagnostics::DocumentSnapshot;
use auto_lsp::m4_project::{
    admit_delivery, decode_frame, FrameStatus, M4Admission, M4Request, ProjectSnapshot,
};
use serde_json::Value;
use support::{
    assert_only_aace_sources, assert_snap_base_empty, change_params, close_params, diagnostics_of,
    file_uri, open_params, position_oracle, range_slice, real_command, show_message_text,
    version_of, LspCli, Prepared, TempWorkspace,
};
use tokio::process::Command;

const COMPONENT_CONFIG: &str = "rules-age-component-v1";
const ORDINARY_CONFIG: &str = "rules-v1";
const UNKNOWN_CONFIG: &str = "rules-unknown-bogus";
const COMPONENT_PUBLISH_WAIT: Duration = Duration::from_secs(10);
const CASE_GATE: Duration = Duration::from_secs(10);

/// Locked C4 `SelectDay(str, int)` component syntax (`m4-project-check.rs`).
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

fn prepared_component_or_skip() -> Option<Prepared> {
    let prepared = support::prepared_or_skip(COMPONENT_CONFIG)?;
    assert_eq!(
        prepared.config_key, COMPONENT_CONFIG,
        "PREPARATION CONFIG MISMATCH: m5_aace_component_diagnostics requires M4PC_CONFIG={COMPONENT_CONFIG}, got `{}`",
        prepared.config_key
    );
    let manifest = std::fs::read_to_string(prepared.frontend.join("MANIFEST"))
        .unwrap_or_else(|err| panic!("PREPARATION MISSING: frontend MANIFEST: {err}"));
    let manifest_config = manifest
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .find(|(k, _)| *k == "config")
        .map(|(_, v)| v)
        .unwrap_or(ORDINARY_CONFIG);
    assert_eq!(
        manifest_config, COMPONENT_CONFIG,
        "PREPARATION STALE: frontend MANIFEST config `{manifest_config}` does not match `{COMPONENT_CONFIG}`"
    );
    Some(prepared)
}

fn wrong_identity(identity: &str) -> String {
    assert_eq!(identity.len(), 64, "identity must be 64 hex chars");
    let mut bytes = identity.as_bytes().to_vec();
    bytes[63] = if bytes[63] == b'0' { b'1' } else { b'0' };
    String::from_utf8(bytes).expect("valid ASCII hex")
}

fn byte_range_after(text: &str, anchor: &str, token: &str) -> (usize, usize) {
    let base = text
        .find(anchor)
        .unwrap_or_else(|| panic!("{anchor:?} not found in source text"));
    let rel = text[base..]
        .find(token)
        .unwrap_or_else(|| panic!("{token:?} not found after {anchor:?}"));
    let start = base + rel;
    (start, start + token.len())
}

fn utf16_range_of(text: &str, start: usize, end: usize) -> (u64, u64, u64, u64) {
    let (sl, sc) = position_oracle(text, start);
    let (el, ec) = position_oracle(text, end);
    (sl, sc, el, ec)
}

/// Independently compute the 0-based UTF-16 ranges for `.d` and `.s` from the
/// author source text (never derived from diagnostic messages) and cross-check
/// them against the locked C4 coordinates.
fn expected_swapped_ranges() -> ((u64, u64, u64, u64), (u64, u64, u64, u64)) {
    let (d_start, d_end) = byte_range_after(COMP_SELECTDAY_BAD, ".SelectDay(", ".d");
    let (s_start, s_end) = byte_range_after(COMP_SELECTDAY_BAD, ".SelectDay(.d, ", ".s");
    let d_utf16 = utf16_range_of(COMP_SELECTDAY_BAD, d_start, d_end);
    let s_utf16 = utf16_range_of(COMP_SELECTDAY_BAD, s_start, s_end);
    assert_eq!(d_utf16, (3, 42, 3, 44));
    assert_eq!(s_utf16, (3, 46, 3, 48));
    (d_utf16, s_utf16)
}

fn assert_swapped_selectday_diagnostics(diagnostics: &[Value]) {
    let (want_d, want_s) = expected_swapped_ranges();
    assert_eq!(
        diagnostics.len(),
        2,
        "swapped SelectDay(str, int) must publish exactly 2 diagnostics: {diagnostics:#?}"
    );
    for (diag, want_range, want_slice) in [
        (&diagnostics[0], want_d, ".d"),
        (&diagnostics[1], want_s, ".s"),
    ] {
        assert_eq!(
            diag["source"].as_str(),
            Some("aace"),
            "diagnostic source must be aace: {diag}"
        );
        assert_eq!(
            diag["code"].as_str(),
            Some("source.type-mismatch"),
            "diagnostic code must be source.type-mismatch: {diag}"
        );
        assert_eq!(
            diag["severity"].as_u64(),
            Some(1),
            "diagnostic severity must be LSP Error (1): {diag}"
        );
        let got_range = (
            diag["range"]["start"]["line"].as_u64().unwrap(),
            diag["range"]["start"]["character"].as_u64().unwrap(),
            diag["range"]["end"]["line"].as_u64().unwrap(),
            diag["range"]["end"]["character"].as_u64().unwrap(),
        );
        assert_eq!(
            got_range, want_range,
            "UTF-16 range must match independent source oracle for `{want_slice}`: {diag}"
        );
        assert_eq!(
            range_slice(COMP_SELECTDAY_BAD, &diag["range"]),
            want_slice,
            "range must slice back to author token `{want_slice}`: {diag}"
        );
    }
}

fn copy_frontend(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).expect("create copied frontend dir");
    for name in ["MANIFEST", "IDENTITY", "units.bin"] {
        std::fs::copy(src.join(name), dst.join(name))
            .unwrap_or_else(|err| panic!("copy frontend {name}: {err}"));
    }
}

/// Thin wrapper around the REAL `m4-project-check` binary used ONLY in the
/// hold-last-good negative test: without the flag file it executes the real
/// binary untouched; when the flag file names a config token, it rewrites ONLY
/// the `config` record and byte-length header of stdin before forwarding to
/// the real `m4-project-check`, so the real producer performs the rejection.
fn write_config_override_wrapper(prepared: &Prepared, flag: &Path, path: &Path) {
    let script = format!(
        r#"#!/bin/sh
flag="{flag}"
real="{real}"
if [ ! -f "$flag" ]; then
  exec "$real" "$@"
fi
new_cfg=$(cat "$flag")
tmp_in=$(mktemp)
tmp_body=$(mktemp)
trap 'rm -f "$tmp_in" "$tmp_body"' EXIT
cat > "$tmp_in"
tail -n +2 "$tmp_in" | sed "s/^config	.*/config	${{new_cfg}}/" > "$tmp_body"
len=$(wc -c < "$tmp_body" | tr -d ' ')
{{ printf 'M4PC/1 request %s\n' "$len"; cat "$tmp_body"; }} | "$real" "$@"
"#,
        flag = flag.display(),
        real = prepared.tool.display()
    );
    std::fs::write(path, script).expect("write config override wrapper");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .expect("chmod config override wrapper");
}

fn run_real_producer(
    tool: &Path,
    frontend: &Path,
    snap_root: &Path,
    frame: &[u8],
) -> (Option<i32>, Vec<u8>, String) {
    let mut child = std::process::Command::new(tool)
        .arg("check")
        .arg("--frontend")
        .arg(frontend)
        .arg("--snap-root")
        .arg(snap_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn real m4-project-check");
    {
        let mut stdin = child.stdin.take().expect("producer stdin");
        stdin.write_all(frame).expect("write M4PC/1 request frame");
    }
    let output = child.wait_with_output().expect("wait m4-project-check");
    (
        output.status.code(),
        output.stdout,
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

// ---------------------------------------------------------------------------
// V-02: Real auto-lsp + real m4-project-check component diagnostics
// ---------------------------------------------------------------------------

#[tokio::test]
async fn m5_lsp_component_open_good_publishes_empty() {
    let started = Instant::now();
    let Some(prepared) = prepared_component_or_skip() else {
        return;
    };
    let workspace = TempWorkspace::new("ui-292-open");
    let main_path = workspace.write("main.at", COMP_SELECTDAY_GOOD);
    let main_uri = file_uri(&main_path);
    let root_uri = file_uri(workspace.root());
    let snap_base = workspace.snap_base();

    let mut cli = LspCli::spawn(real_command(&prepared, &snap_base)).expect("spawn auto-lsp");
    cli.initialize(Some(root_uri)).await.expect("initialize");

    let mark = cli.seen.len();
    cli.notify(
        "textDocument/didOpen",
        open_params(&main_uri, 1, COMP_SELECTDAY_GOOD),
    )
    .await
    .expect("didOpen clean component");
    cli.wait_for_publishes(mark, &[(&main_uri, 1)], COMPONENT_PUBLISH_WAIT)
        .await
        .expect("empty diagnostics for clean SelectDay");

    let publishes = cli.publishes_since(&main_uri, mark);
    let last = publishes.last().expect("main publish");
    assert_eq!(version_of(last), Some(1));
    assert!(
        diagnostics_of(last).is_empty(),
        "clean SelectDay must publish empty diagnostics: {last}"
    );
    assert_only_aace_sources(&cli.seen);
    assert_eq!(
        std::fs::read_to_string(&main_path).unwrap(),
        COMP_SELECTDAY_GOOD
    );
    assert_snap_base_empty(&snap_base);

    let mark = cli.seen.len();
    cli.notify("textDocument/didClose", close_params(&main_uri))
        .await
        .expect("didClose");
    cli.settle(Duration::from_millis(150))
        .await
        .expect("settle close");
    assert!(
        cli.publishes_since(&main_uri, mark).is_empty(),
        "didClose alone must not publish or clear: {:?}",
        &cli.seen[mark..]
    );
    cli.shutdown().await.expect("shutdown");
    assert_snap_base_empty(&snap_base);

    let elapsed = started.elapsed();
    eprintln!(
        "m5_lsp_component_open_good_publishes_empty: {:.3}s",
        elapsed.as_secs_f64()
    );
    assert!(
        elapsed <= CASE_GATE,
        "m5_lsp_component_open_good_publishes_empty exceeded 10s gate: {elapsed:?}"
    );
}

#[tokio::test]
async fn m5_lsp_component_unsaved_swapped_args_locates_both_spans() {
    let started = Instant::now();
    let Some(prepared) = prepared_component_or_skip() else {
        return;
    };
    let workspace = TempWorkspace::new("ui-292-bad");
    // Disk holds the clean version; the swap happens only in an unsaved didChange.
    let main_path = workspace.write("main.at", COMP_SELECTDAY_GOOD);
    let main_uri = file_uri(&main_path);
    let root_uri = file_uri(workspace.root());
    let snap_base = workspace.snap_base();

    let mut cli = LspCli::spawn(real_command(&prepared, &snap_base)).expect("spawn auto-lsp");
    cli.initialize(Some(root_uri)).await.expect("initialize");

    let mark = cli.seen.len();
    cli.notify(
        "textDocument/didOpen",
        open_params(&main_uri, 1, COMP_SELECTDAY_GOOD),
    )
    .await
    .expect("didOpen clean component");
    cli.notify(
        "textDocument/didChange",
        change_params(&main_uri, 2, COMP_SELECTDAY_BAD),
    )
    .await
    .expect("didChange swapped args");
    cli.wait_for_publishes(mark, &[(&main_uri, 2)], COMPONENT_PUBLISH_WAIT)
        .await
        .expect("two diagnostics for unsaved swapped SelectDay arguments");

    let publishes = cli.publishes_since(&main_uri, mark);
    let last = publishes.last().expect("main v2 publish");
    assert_eq!(last["params"]["uri"].as_str(), Some(main_uri.as_str()));
    assert_eq!(version_of(last), Some(2));
    assert_swapped_selectday_diagnostics(diagnostics_of(last));
    assert_only_aace_sources(&cli.seen);
    assert_eq!(
        std::fs::read_to_string(&main_path).unwrap(),
        COMP_SELECTDAY_GOOD,
        "unsaved edit must never modify the disk file"
    );
    assert_snap_base_empty(&snap_base);

    let mark = cli.seen.len();
    cli.notify("textDocument/didClose", close_params(&main_uri))
        .await
        .expect("didClose");
    cli.settle(Duration::from_millis(150))
        .await
        .expect("settle close");
    assert!(
        cli.publishes_since(&main_uri, mark).is_empty(),
        "didClose alone must not publish or clear: {:?}",
        &cli.seen[mark..]
    );
    cli.shutdown().await.expect("shutdown");
    assert_snap_base_empty(&snap_base);

    let elapsed = started.elapsed();
    eprintln!(
        "m5_lsp_component_unsaved_swapped_args_locates_both_spans: {:.3}s",
        elapsed.as_secs_f64()
    );
    assert!(
        elapsed <= CASE_GATE,
        "m5_lsp_component_unsaved_swapped_args_locates_both_spans exceeded 10s gate: {elapsed:?}"
    );
}

#[tokio::test]
async fn m5_lsp_component_unsaved_repair_clears_diagnostics_and_preserves_disk() {
    let started = Instant::now();
    let Some(prepared) = prepared_component_or_skip() else {
        return;
    };
    let workspace = TempWorkspace::new("ui-292-repair");
    // Disk holds the broken version; the unsaved didChange repairs it back to (.s, .d).
    let main_path = workspace.write("main.at", COMP_SELECTDAY_BAD);
    let main_uri = file_uri(&main_path);
    let root_uri = file_uri(workspace.root());
    let snap_base = workspace.snap_base();

    let mut cli = LspCli::spawn(real_command(&prepared, &snap_base)).expect("spawn auto-lsp");
    cli.initialize(Some(root_uri)).await.expect("initialize");

    let mark = cli.seen.len();
    cli.notify(
        "textDocument/didOpen",
        open_params(&main_uri, 1, COMP_SELECTDAY_BAD),
    )
    .await
    .expect("didOpen broken component");
    cli.notify(
        "textDocument/didChange",
        change_params(&main_uri, 2, COMP_SELECTDAY_GOOD),
    )
    .await
    .expect("didChange repaired component");
    cli.wait_for_publishes(mark, &[(&main_uri, 2)], COMPONENT_PUBLISH_WAIT)
        .await
        .expect("empty publish clearing diagnostics after unsaved repair");

    let publishes = cli.publishes_since(&main_uri, mark);
    let last = publishes.last().expect("main repaired v2 publish");
    assert_eq!(last["params"]["uri"].as_str(), Some(main_uri.as_str()));
    assert_eq!(version_of(last), Some(2));
    assert!(
        diagnostics_of(last).is_empty(),
        "repaired SelectDay must publish empty diagnostics on the new version: {last}"
    );
    assert_only_aace_sources(&cli.seen);
    assert_eq!(
        std::fs::read_to_string(&main_path).unwrap(),
        COMP_SELECTDAY_BAD,
        "unsaved repair must leave the original disk file unchanged"
    );
    assert_snap_base_empty(&snap_base);

    let mark = cli.seen.len();
    cli.notify("textDocument/didClose", close_params(&main_uri))
        .await
        .expect("didClose");
    cli.settle(Duration::from_millis(150))
        .await
        .expect("settle close");
    assert!(
        cli.publishes_since(&main_uri, mark).is_empty(),
        "didClose alone must not publish or clear: {:?}",
        &cli.seen[mark..]
    );
    cli.shutdown().await.expect("shutdown");
    assert_snap_base_empty(&snap_base);

    let elapsed = started.elapsed();
    eprintln!(
        "m5_lsp_component_unsaved_repair_clears_diagnostics_and_preserves_disk: {:.3}s",
        elapsed.as_secs_f64()
    );
    assert!(
        elapsed <= CASE_GATE,
        "m5_lsp_component_unsaved_repair_clears_diagnostics_and_preserves_disk exceeded 10s gate: {elapsed:?}"
    );
}

// ---------------------------------------------------------------------------
// V-02 (pure protocol): repair clear + late stale bad result refusal
// ---------------------------------------------------------------------------

fn component_pure_frame(
    request: &M4Request,
    status: &str,
    located: &[(&str, &str, usize, usize, &str)],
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
            "PUBLISH 163"
        } else {
            "CHECK event 2"
        }
    ));
    payload.push_str(&format!("files\t{}\n", snapshot.docs.len()));
    for (i, doc) in snapshot.docs.iter().enumerate() {
        payload.push_str(&format!(
            "affect\t{}\t{}\t{}\t{}\n",
            i, doc.name, doc.version, doc.epoch
        ));
    }
    payload.push_str(&format!("diagnostics\t{}\n", located.len()));
    for (index, (file, code, start, end, slice)) in located.iter().enumerate() {
        payload.push_str(&format!(
            "diag\t{}\tordinary\t{}\t{}\t{}..{}\t0\t-\t-..-\t{}\n",
            index,
            code,
            file,
            start,
            end,
            escape(slice)
        ));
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
fn m5_lsp_component_repair_clears_prior_errors_and_refuses_late_bad_result() {
    let started = Instant::now();
    let workspace = TempWorkspace::new("ui-292-pure");
    let main_uri = file_uri(&workspace.root().join("main.at"));
    let frontend = "b".repeat(64);

    let bad_docs = vec![DocumentSnapshot {
        uri: main_uri.clone(),
        version: 2,
        generation: 2,
        open_epoch: 1,
        content: COMP_SELECTDAY_BAD.to_string(),
    }];
    let bad_snap = ProjectSnapshot::from_documents(
        &bad_docs,
        Some(workspace.root()),
        &main_uri,
        COMPONENT_CONFIG,
        &frontend,
    )
    .expect("bad snapshot");
    let bad_req = M4Request::encode("req-bad-v2".to_string(), bad_snap.clone()).expect("bad req");
    let (d_start, d_end) = byte_range_after(COMP_SELECTDAY_BAD, ".SelectDay(", ".d");
    let (s_start, s_end) = byte_range_after(COMP_SELECTDAY_BAD, ".SelectDay(.d, ", ".s");
    let bad_frame = component_pure_frame(
        &bad_req,
        "diagnostics",
        &[
            ("main.at", "source.type-mismatch", d_start, d_end, ".d"),
            ("main.at", "source.type-mismatch", s_start, s_end, ".s"),
        ],
    );

    // v2 bad result publishes both diagnostics at the exact UTF-16 ranges.
    let (want_d, want_s) = expected_swapped_ranges();
    match admit_delivery(
        &bad_req,
        &bad_frame,
        Some(0),
        false,
        Ok(&bad_snap),
        Some(&frontend),
    ) {
        M4Admission::Applied(applied) => {
            assert_eq!(applied.publications.len(), 1);
            let pub_v2 = &applied.publications[0];
            assert_eq!(pub_v2.uri, main_uri);
            assert_eq!(pub_v2.version, 2);
            assert_eq!(pub_v2.diagnostics.len(), 2);
            assert_eq!(pub_v2.diagnostics[0].source.as_deref(), Some("aace"));
            assert_eq!(
                (
                    pub_v2.diagnostics[0].range.start.line as u64,
                    pub_v2.diagnostics[0].range.start.character as u64,
                    pub_v2.diagnostics[0].range.end.line as u64,
                    pub_v2.diagnostics[0].range.end.character as u64,
                ),
                want_d
            );
            assert_eq!(
                (
                    pub_v2.diagnostics[1].range.start.line as u64,
                    pub_v2.diagnostics[1].range.start.character as u64,
                    pub_v2.diagnostics[1].range.end.line as u64,
                    pub_v2.diagnostics[1].range.end.character as u64,
                ),
                want_s
            );
        }
        other => panic!("expected Applied for v2 bad, got {other:?}"),
    }

    // v3 repair clears main.at with an explicit empty diagnostics publication.
    let good_docs = vec![DocumentSnapshot {
        uri: main_uri.clone(),
        version: 3,
        generation: 3,
        open_epoch: 1,
        content: COMP_SELECTDAY_GOOD.to_string(),
    }];
    let good_snap = ProjectSnapshot::from_documents(
        &good_docs,
        Some(workspace.root()),
        &main_uri,
        COMPONENT_CONFIG,
        &frontend,
    )
    .expect("good snapshot");
    let good_req =
        M4Request::encode("req-good-v3".to_string(), good_snap.clone()).expect("good req");
    let good_frame = component_pure_frame(&good_req, "publish", &[]);
    match admit_delivery(
        &good_req,
        &good_frame,
        Some(0),
        false,
        Ok(&good_snap),
        Some(&frontend),
    ) {
        M4Admission::Applied(applied) => {
            assert_eq!(applied.publications.len(), 1);
            assert_eq!(applied.publications[0].uri, main_uri);
            assert_eq!(applied.publications[0].version, 3);
            assert!(applied.publications[0].diagnostics.is_empty());
        }
        other => panic!("expected Applied clear for v3 good, got {other:?}"),
    }

    // Late v2 bad result arriving after v3 repair must be refused and never resurrect errors.
    let late = admit_delivery(
        &bad_req,
        &bad_frame,
        Some(0),
        false,
        Ok(&good_snap),
        Some(&frontend),
    );
    assert!(
        matches!(
            late,
            M4Admission::StaleEntry | M4Admission::DocumentsChanged
        ),
        "late v2 result must be refused after v3 repair, got {late:?}"
    );

    let elapsed = started.elapsed();
    eprintln!(
        "m5_lsp_component_repair_clears_prior_errors_and_refuses_late_bad_result: {:.3}s",
        elapsed.as_secs_f64()
    );
    assert!(elapsed <= CASE_GATE);
}

// ---------------------------------------------------------------------------
// V-03: Producer direct rejection + real LSP negative controls & hold-last-good
// ---------------------------------------------------------------------------

#[test]
fn m5_producer_rejects_config_mismatch_unknown_and_wrong_identity_without_materializing() {
    let started = Instant::now();
    let Some(prepared) = prepared_component_or_skip() else {
        return;
    };
    let workspace = TempWorkspace::new("ui-292-producer-neg");
    let main_path = workspace.write("main.at", COMP_SELECTDAY_GOOD);
    let main_uri = file_uri(&main_path);
    let docs = vec![DocumentSnapshot {
        uri: main_uri.clone(),
        version: 1,
        generation: 1,
        open_epoch: 1,
        content: COMP_SELECTDAY_GOOD.to_string(),
    }];

    let flipped_id = wrong_identity(&prepared.identity);
    let cases = [
        (
            "config-mismatch",
            ORDINARY_CONFIG,
            prepared.identity.as_str(),
            "config-mismatch",
        ),
        (
            "config-unknown",
            UNKNOWN_CONFIG,
            prepared.identity.as_str(),
            "config-unknown",
        ),
        (
            "wrong-identity",
            COMPONENT_CONFIG,
            flipped_id.as_str(),
            "frontend-unknown",
        ),
    ];
    for (label, config, identity, expected_code) in cases {
        let snap_root = workspace.group.join(format!("snap-{label}"));
        std::fs::create_dir_all(&snap_root).expect("create producer snap root");
        let snapshot = ProjectSnapshot::from_documents(
            &docs,
            Some(workspace.root()),
            &main_uri,
            config,
            identity,
        )
        .expect("build request snapshot");
        let request = M4Request::encode(format!("req-{label}"), snapshot).expect("encode request");
        let (exit, stdout, stderr) = run_real_producer(
            &prepared.tool,
            &prepared.frontend,
            &snap_root,
            &request.frame,
        );
        assert_eq!(
            exit,
            Some(2),
            "{label}: producer must exit with code 2 (rejected), stderr={stderr}"
        );
        let decoded = decode_frame(&stdout)
            .unwrap_or_else(|err| panic!("{label}: invalid response frame: {err:?}"));
        assert_eq!(
            decoded,
            (FrameStatus::Rejected, expected_code.to_string(), None),
            "{label}: unexpected rejection frame"
        );
        assert_snap_base_empty(&snap_root);
    }

    // `prepare` with an unknown config must also fail without creating the output directory.
    let bad_prepare_out = workspace.group.join("refused-prepare-out");
    let out = std::process::Command::new(&prepared.tool)
        .arg("prepare")
        .arg("--out")
        .arg(&bad_prepare_out)
        .arg("--config")
        .arg(UNKNOWN_CONFIG)
        .output()
        .expect("run m4-project-check prepare with unknown config");
    assert!(
        !out.status.success(),
        "prepare with unknown config must fail"
    );
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        combined.contains("config-unknown"),
        "refused prepare must name config-unknown: {combined}"
    );
    assert!(
        !bad_prepare_out.exists(),
        "refused prepare must create no output directory"
    );

    let elapsed = started.elapsed();
    eprintln!(
        "m5_producer_rejects_config_mismatch_unknown_and_wrong_identity_without_materializing: {:.3}s",
        elapsed.as_secs_f64()
    );
    assert!(elapsed <= CASE_GATE);
}

#[tokio::test]
async fn m5_lsp_component_bad_config_and_wrong_identity_never_publish_or_fallback() {
    let started = Instant::now();
    let Some(prepared) = prepared_component_or_skip() else {
        return;
    };
    let flipped_id = wrong_identity(&prepared.identity);
    let cases = [
        (
            "config-mismatch",
            ORDINARY_CONFIG,
            prepared.identity.as_str(),
            "m4.tool/rejected",
            "config-mismatch",
            false,
        ),
        (
            "config-unknown",
            UNKNOWN_CONFIG,
            prepared.identity.as_str(),
            "m4.tool/rejected",
            "config-unknown",
            false,
        ),
        (
            "wrong-identity",
            COMPONENT_CONFIG,
            flipped_id.as_str(),
            "m4.config/frontend-identity-mismatch",
            "recorded identity",
            true,
        ),
    ];

    for (label, config, identity, needle1, needle2, report_on_init) in cases {
        let workspace = TempWorkspace::new(&format!("ui-292-neg-{label}"));
        let main_path = workspace.write("main.at", COMP_SELECTDAY_BAD);
        let main_uri = file_uri(&main_path);
        let root_uri = file_uri(workspace.root());
        let snap_base = workspace.snap_base();

        let mut command = Command::new(env!("CARGO_BIN_EXE_auto-lsp"));
        command
            .env("AUTO_LSP_M4_PROJECT_CHECK_TOOL", &prepared.tool)
            .env("AUTO_LSP_M4_PROJECT_CHECK_FRONTEND", &prepared.frontend)
            .env("AUTO_LSP_M4_PROJECT_CHECK_IDENTITY", identity)
            .env("AUTO_LSP_M4_PROJECT_CHECK_CONFIG", config)
            .env("AUTO_LSP_M4_PROJECT_CHECK_SNAP_ROOT", &snap_base);

        let mut cli = LspCli::spawn(command).expect("spawn auto-lsp");
        let init_mark = cli.seen.len();
        cli.initialize(Some(root_uri)).await.expect("initialize");

        if report_on_init {
            let msg = cli
                .wait_for_show_message(init_mark, needle1, Duration::from_secs(3))
                .await
                .unwrap_or_else(|err| panic!("{label}: missing init showMessage: {err}"));
            assert!(
                show_message_text(&msg).contains(needle2),
                "{label}: showMessage missing `{needle2}`: {msg}"
            );
        }

        let open_mark = cli.seen.len();
        cli.notify(
            "textDocument/didOpen",
            open_params(&main_uri, 1, COMP_SELECTDAY_BAD),
        )
        .await
        .expect("didOpen under invalid config");

        if !report_on_init {
            let msg = cli
                .wait_for_show_message(open_mark, needle1, Duration::from_secs(3))
                .await
                .unwrap_or_else(|err| panic!("{label}: missing rejection showMessage: {err}"));
            assert!(
                show_message_text(&msg).contains(needle2),
                "{label}: showMessage missing `{needle2}`: {msg}"
            );
        }

        cli.settle(Duration::from_millis(150))
            .await
            .expect("settle negative case");
        assert!(
            !cli.any_publish_since(0),
            "{label}: failed config must never publish diagnostics or fall back to RACE: {:?}",
            cli.seen
        );
        assert_eq!(
            std::fs::read_to_string(&main_path).unwrap(),
            COMP_SELECTDAY_BAD
        );
        assert_snap_base_empty(&snap_base);

        cli.notify("textDocument/didClose", close_params(&main_uri))
            .await
            .expect("didClose");
        cli.shutdown().await.expect("shutdown");
        assert_snap_base_empty(&snap_base);
    }

    let elapsed = started.elapsed();
    eprintln!(
        "m5_lsp_component_bad_config_and_wrong_identity_never_publish_or_fallback: {:.3}s",
        elapsed.as_secs_f64()
    );
    assert!(elapsed <= CASE_GATE);
}

#[tokio::test]
async fn m5_lsp_component_config_failures_preserve_prior_visible_diagnostics() {
    let started = Instant::now();
    let Some(prepared) = prepared_component_or_skip() else {
        return;
    };
    let workspace = TempWorkspace::new("ui-292-hold");
    let main_path = workspace.write("main.at", COMP_SELECTDAY_GOOD);
    let main_uri = file_uri(&main_path);
    let root_uri = file_uri(workspace.root());
    let snap_base = workspace.snap_base();

    let copied_frontend = workspace.group.join("component-frontend");
    copy_frontend(&prepared.frontend, &copied_frontend);
    let flag = workspace.group.join("override-config");
    let wrapper = workspace.group.join("config-override-m4-project-check");
    write_config_override_wrapper(&prepared, &flag, &wrapper);

    let mut command = real_command(&prepared, &snap_base);
    command
        .env("AUTO_LSP_M4_PROJECT_CHECK_TOOL", &wrapper)
        .env("AUTO_LSP_M4_PROJECT_CHECK_FRONTEND", &copied_frontend);
    let mut cli = LspCli::spawn(command).expect("spawn auto-lsp");
    cli.initialize(Some(root_uri)).await.expect("initialize");

    // Step 1: establish real visible component error diagnostics on v1.
    let mark = cli.seen.len();
    cli.notify(
        "textDocument/didOpen",
        open_params(&main_uri, 1, COMP_SELECTDAY_BAD),
    )
    .await
    .expect("didOpen bad component");
    cli.wait_for_publishes(mark, &[(&main_uri, 1)], COMPONENT_PUBLISH_WAIT)
        .await
        .expect("initial visible component diagnostics");
    let initial = cli
        .publishes_since(&main_uri, mark)
        .last()
        .copied()
        .expect("initial main publish");
    assert_eq!(version_of(initial), Some(1));
    assert_swapped_selectday_diagnostics(diagnostics_of(initial));
    assert_snap_base_empty(&snap_base);

    // Step 2 & 3: real producer rejects `config-mismatch` and `config-unknown`
    // (exit 2, zero materialization); prior v1 diagnostics remain untouched.
    for (version, override_cfg, expected_code) in [
        (2i64, ORDINARY_CONFIG, "config-mismatch"),
        (3i64, UNKNOWN_CONFIG, "config-unknown"),
    ] {
        std::fs::write(&flag, override_cfg).expect("write config override flag");
        let mark = cli.seen.len();
        cli.notify(
            "textDocument/didChange",
            change_params(&main_uri, version, COMP_SELECTDAY_BAD),
        )
        .await
        .expect("didChange under overridden config");
        let msg = cli
            .wait_for_show_message(mark, "m4.tool/rejected", Duration::from_secs(3))
            .await
            .unwrap_or_else(|err| panic!("{expected_code}: missing showMessage: {err}"));
        assert!(
            show_message_text(&msg).contains(expected_code),
            "{expected_code}: showMessage did not carry exact rejection code: {msg}"
        );
        assert!(
            !cli.any_publish_since(mark),
            "{expected_code}: failed check must neither publish nor clear prior diagnostics: {:?}",
            &cli.seen[mark..]
        );
        let preserved = cli
            .publishes_since(&main_uri, 0)
            .last()
            .copied()
            .expect("prior v1 diagnostics must remain the latest publish");
        assert_eq!(version_of(preserved), Some(1));
        assert_eq!(diagnostics_of(preserved).len(), 2);
        assert_snap_base_empty(&snap_base);
    }

    // Step 4: wrong frontend identity on disk -> preflight rejects before spawn,
    // prior v1 diagnostics remain untouched.
    let _ = std::fs::remove_file(&flag);
    std::fs::write(
        copied_frontend.join("IDENTITY"),
        format!("{}\n", wrong_identity(&prepared.identity)),
    )
    .expect("mutate copied frontend IDENTITY");
    let mark = cli.seen.len();
    cli.notify(
        "textDocument/didChange",
        change_params(&main_uri, 4, COMP_SELECTDAY_BAD),
    )
    .await
    .expect("didChange after identity mismatch");
    cli.wait_for_show_message(
        mark,
        "m4.config/frontend-identity-mismatch",
        Duration::from_secs(3),
    )
    .await
    .expect("identity mismatch must be reported");
    assert!(
        !cli.any_publish_since(mark),
        "identity mismatch must neither publish nor clear prior diagnostics: {:?}",
        &cli.seen[mark..]
    );
    let preserved = cli
        .publishes_since(&main_uri, 0)
        .last()
        .copied()
        .expect("prior v1 diagnostics still published");
    assert_eq!(version_of(preserved), Some(1));
    assert_eq!(diagnostics_of(preserved).len(), 2);
    assert_only_aace_sources(&cli.seen);
    assert_eq!(
        std::fs::read_to_string(&main_path).unwrap(),
        COMP_SELECTDAY_GOOD
    );
    assert_snap_base_empty(&snap_base);

    // Step 5: close & shutdown clean up snapshots without stray publishes.
    let mark = cli.seen.len();
    cli.notify("textDocument/didClose", close_params(&main_uri))
        .await
        .expect("didClose");
    cli.settle(Duration::from_millis(150))
        .await
        .expect("settle close");
    assert!(
        !cli.any_publish_since(mark),
        "didClose must not publish or clear: {:?}",
        &cli.seen[mark..]
    );
    cli.shutdown().await.expect("shutdown");
    assert_snap_base_empty(&snap_base);

    let elapsed = started.elapsed();
    eprintln!(
        "m5_lsp_component_config_failures_preserve_prior_visible_diagnostics: {:.3}s",
        elapsed.as_secs_f64()
    );
    assert!(
        elapsed <= CASE_GATE,
        "m5_lsp_component_config_failures_preserve_prior_visible_diagnostics exceeded 10s gate: {elapsed:?}"
    );
}
