//! PLAN-1172 (AC-HOST B layer): the host side of the AC guest's service
//! table, on the engine an AutoUI bridge adopts.
//!
//! A module that names a host service is not adopted until the host offers
//! a provider that was granted, serves and signs every service the code
//! touches. An immediate service answers inside the dispatch; a suspendable
//! one leaves the dispatch in flight (the entry answered `1`), the bridge
//! pumps the provider, and the replay commits exactly once — the provider
//! saw the call once. One suspended dispatch per instance (the AV park
//! rule); instances never see each other's journals; nothing settles after
//! the engine is released.
//!
//! Preparation (never inside a case): the text runtime
//! (`ACE_TEXT_RUNTIME_LIB`), built by the `ace-native` tool.

#![cfg(all(windows, feature = "ace-bridge"))]

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use ace_native::acmod_host::service_id;
use auto_ui_runtime::ui::ace_ac_guest::{AcGuestEngine, SourceBinding};
use auto_ui_runtime::ui::ace_ac_host::{AcHostProvider, HostArgValue, HostStart, HostValue};
use auto_ui_runtime::ui::ace_state_bridge::{AceStateValue, DispatchOutcome, DropReason};

const PROBE: &str = r#"
node HostProbe {
    msg { Line, Fetch, Count }
    model {
        var n int = 0
        var s str = ""
    }
    view { col { text "probe" } }
    on {
        .Line -> { .n = code_editor_cursor_line("ed") + 1 }
        .Fetch -> { .s = Http.get("auto:back:/probe") }
        .Count -> { .n = .n + 1 }
    }
}
"#;

fn line_service() -> u32 {
    service_id("auto.widget.editor.cursor-line.v1").unwrap()
}

fn get_service() -> u32 {
    service_id("auto.http.get.v1").unwrap()
}

fn file_service(symbol: &str) -> u32 {
    service_id(symbol).unwrap()
}

fn grants() -> Vec<String> {
    [
        "http.client/1",
        "widget.editor/1",
        "widget.host/1",
        "json.value/1",
    ]
    .iter()
    .map(|g| g.to_string())
    .collect()
}

/// The file calls of the W2 pages (`File.read_text`/`File.write_text`).
const FILES: &str = r#"
node FileProbe {
    msg { Read, Write, Outside }
    model {
        var s str = ""
        var n int = 0
    }
    view { col { text "files" } }
    on {
        .Read -> { .s = File.read_text("note.txt") }
        .Write -> {
            File.write_text("out.txt", "written")
            .n = .n + 1
        }
        .Outside -> { .s = File.read_text("../secret.txt") }
        .Overwrite -> {
            File.write_text("note.txt", "OVERWRITTEN")
            .n = .n + 1
        }
    }
}
"#;

/// The journal integrity cases (review r1 R-02): the handler's path and
/// its arguments depend on state an interleaved dispatch can change.
const PATH: &str = r#"
widget PathProbe {
    msg { Fetch, Bump, Retarget }
    model {
        var s str = ""
        var n int = 0
        var url str = "first"
    }
    view { col { text "path" } }
    on {
        .Fetch -> { if .n == 0 { .s = Http.get(.url) } }
        .Bump -> { .n = .n + 1 }
        .Retarget -> { .url = "second" }
    }
}
"#;

/// Sixty-five sequential requests: one suspension each.
fn many_requests() -> String {
    let mut body = String::new();
    for index in 1..=65 {
        body.push_str(&format!(".s = Http.get(\"u{index}\")\n"));
    }
    format!(
        "widget ManyProbe {{\n    msg {{ Go }}\n    model {{ var s str = \"\" }}\n    \
         view {{ col {{ text \"many\" }} }}\n    on {{ .Go -> {{\n{body}    }} }}\n}}\n"
    )
}

/// An immediate call with an external effect beside a suspendable one
/// (review r1 R-07).
const EFFECT: &str = r#"
widget EffectProbe {
    msg { Fetch, WriteThenFetch, Read }
    model { var s str = "" }
    view { col { text "effect" } }
    on {
        .Fetch -> { .s = Http.get("a") }
        .WriteThenFetch -> {
            File.write_text("out.txt", "x")
            .s = Http.get("b")
        }
        .Read -> { .s = File.read_text("in.txt") }
    }
}
"#;

fn skip_if_unprepared() -> bool {
    if std::env::var_os("ACE_TEXT_RUNTIME_LIB").is_none() {
        eprintln!("SKIP: ACE_TEXT_RUNTIME_LIB is not set");
        return true;
    }
    false
}

/// What a test observes of its fake host.
#[derive(Clone, Default)]
struct Seen {
    calls: Arc<Mutex<Vec<(u32, Vec<HostArgValue>)>>>,
    /// Jobs the host has not answered yet, in order.
    open: Arc<Mutex<VecDeque<u64>>>,
    answers: Arc<Mutex<Vec<(u64, Result<HostValue, i32>)>>>,
    cancelled: Arc<AtomicU64>,
}

impl Seen {
    fn calls_of(&self, service: u32) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(s, _)| *s == service)
            .count()
    }

    /// Answer the oldest open job with a text.
    fn settle(&self, value: &str) {
        let job = self.open.lock().unwrap().pop_front().expect("an open job");
        self.answers
            .lock()
            .unwrap()
            .push((job, Ok(HostValue::Text(value.to_string()))));
    }
}

/// A host that answers editor calls at once and holds HTTP calls as jobs
/// until the test settles them.
struct FakeHost {
    served: Vec<u32>,
    line: i32,
    seen: Seen,
    next_job: u64,
}

impl FakeHost {
    fn new(served: &[u32], seen: &Seen) -> Self {
        FakeHost {
            served: served.to_vec(),
            line: 0,
            seen: seen.clone(),
            next_job: 0,
        }
    }
}

impl AcHostProvider for FakeHost {
    fn services(&self) -> Vec<u32> {
        self.served.clone()
    }

    fn start(
        &mut self,
        _instance: usize,
        service: u32,
        args: &[HostArgValue],
    ) -> Result<HostStart, i32> {
        self.seen
            .calls
            .lock()
            .unwrap()
            .push((service, args.to_vec()));
        if !self.served.contains(&service) {
            return Err(ace_native::acmod_host::ST_UNSUPPORTED);
        }
        if service == line_service() {
            return Ok(HostStart::Done(Ok(HostValue::Int(self.line))));
        }
        if service == file_service("auto.widget.file.read-text.v1") {
            return Ok(HostStart::Done(Ok(HostValue::Text("read".to_string()))));
        }
        let job = self.next_job;
        self.next_job += 1;
        self.seen.open.lock().unwrap().push_back(job);
        Ok(HostStart::Job(job))
    }

    fn poll(&mut self, job: u64) -> Option<Result<HostValue, i32>> {
        let mut answers = self.seen.answers.lock().unwrap();
        let index = answers.iter().position(|(id, _)| *id == job)?;
        Some(answers.remove(index).1)
    }

    fn cancel(&mut self, job: u64) {
        self.seen.cancelled.fetch_add(1, Ordering::SeqCst);
        self.seen.open.lock().unwrap().retain(|id| *id != job);
    }
}

static LOAD_SEQ: AtomicU64 = AtomicU64::new(0);

fn load(source: &str, instances: usize) -> AcGuestEngine {
    LOAD_SEQ.fetch_add(1, Ordering::SeqCst);
    let path = format!("host-probe-{}.at", LOAD_SEQ.load(Ordering::SeqCst));
    AcGuestEngine::load(source, &path, instances, None, SourceBinding::Require)
        .unwrap_or_else(|e| panic!("load: {e}"))
}

fn value(engine: &AcGuestEngine, identity: &str, name: &str) -> AceStateValue {
    engine
        .read_all(identity)
        .expect("states")
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v)
        .unwrap_or_else(|| panic!("cell {name}"))
}

fn str_of(engine: &AcGuestEngine, identity: &str, name: &str) -> String {
    match value(engine, identity, name) {
        AceStateValue::Str(text) => text,
        other => panic!("{name} is not str: {other:?}"),
    }
}

fn int_of(engine: &AcGuestEngine, identity: &str, name: &str) -> i32 {
    match value(engine, identity, name) {
        AceStateValue::Int(value) => value,
        other => panic!("{name} is not int: {other:?}"),
    }
}

/// A bound engine with the probe, `instances` roots and a fake host.
fn adopted(instances: usize) -> (AcGuestEngine, Seen) {
    adopted_source(PROBE, instances)
}

/// The same for another source.
fn adopted_source(source: &str, instances: usize) -> (AcGuestEngine, Seen) {
    let seen = Seen::default();
    let mut engine = load(source, instances);
    engine
        .set_host_provider(
            Box::new(FakeHost::new(
                &[
                    line_service(),
                    get_service(),
                    file_service("auto.widget.file.read-text.v1"),
                    file_service("auto.widget.file.write-text.v1"),
                ],
                &seen,
            )),
            &grants(),
        )
        .expect("the offer is accepted");
    engine.run_init().expect("init binds");
    (engine, seen)
}

/// A module that names a host service is refused before any handler when
/// the host offers no provider (V-01).
#[test]
fn a_host_module_is_refused_before_any_handler_without_a_provider() {
    if skip_if_unprepared() {
        return;
    }
    let mut engine = load(PROBE, 1);
    assert!(engine.needs_host());
    let error = engine.run_init().expect_err("no provider offered");
    assert!(error.contains("ac.host.no-provider"), "{error}");
    assert!(error.contains("auto.http.get.v1"), "{error}");
    assert!(
        error.contains("auto.widget.editor.cursor-line.v1"),
        "{error}"
    );
    assert_eq!(engine.host_provider_calls(), 0, "the host saw nothing");
}

/// The offer is checked service by service: an ungranted capability and an
/// unserved service are each a named refusal (V-01 negative controls).
#[test]
fn a_provider_unserved_or_ungranted_is_refused_by_name() {
    if skip_if_unprepared() {
        return;
    }
    let seen = Seen::default();
    let mut engine = load(PROBE, 1);
    let error = engine
        .set_host_provider(
            Box::new(FakeHost::new(&[line_service(), get_service()], &seen)),
            &["json.value/1".to_string()],
        )
        .expect_err("ungranted");
    assert!(error.contains("ac.host.unauthorized"), "{error}");

    let mut engine = load(PROBE, 1);
    let error = engine
        .set_host_provider(Box::new(FakeHost::new(&[line_service()], &seen)), &grants())
        .expect_err("unserved");
    assert!(error.contains("ac.host.service-missing"), "{error}");
    assert!(error.contains("auto.http.get.v1"), "{error}");
    assert!(engine.run_init().is_err(), "still no provider");

    // A granted and served offer binds; an immediate service answers in
    // the dispatch, and nothing reaches the host before it is bound.
    let (mut engine, seen) = adopted(1);
    assert_eq!(seen.calls.lock().unwrap().len(), 0, "init made no call");
    let (outcome, _) = engine.dispatch("i0", "Line", None).expect("dispatch");
    assert!(matches!(outcome, DispatchOutcome::Delivered(_)));
    assert_eq!(int_of(&engine, "i0", "n"), 1);
    assert_eq!(seen.calls_of(line_service()), 1);
}

/// A suspendable call leaves the dispatch in flight; the provider is asked
/// once; the replay commits once and reads state back.
#[test]
fn a_pending_call_stays_in_flight_and_the_replay_commits_once() {
    if skip_if_unprepared() {
        return;
    }
    let (mut engine, seen) = adopted(1);
    let (outcome, _) = engine.dispatch("i0", "Fetch", None).expect("dispatch");
    assert!(matches!(outcome, DispatchOutcome::InFlight), "{outcome:?}");
    assert_eq!(engine.host_in_flight("i0"), 1);
    assert_eq!(
        str_of(&engine, "i0", "s"),
        "",
        "nothing adopted while pending"
    );
    assert_eq!(seen.calls_of(get_service()), 1, "the call was issued once");
    // Nothing settled: the pump changes nothing.
    let (done, failed) = engine.poll_host();
    assert!(done.is_empty() && failed.is_empty());
    assert_eq!(engine.host_in_flight("i0"), 1);
    // A dispatch that does not suspend still commits (AV: the session is
    // not frozen by a park).
    let (outcome, _) = engine.dispatch("i0", "Count", None).expect("count");
    assert!(matches!(outcome, DispatchOutcome::Delivered(_)));
    assert_eq!(int_of(&engine, "i0", "n"), 1);
    // A second suspending dispatch gives way (the AV busy rule): silent,
    // and the provider is not asked again.
    let (outcome, _) = engine.dispatch("i0", "Fetch", None).expect("second fetch");
    assert!(
        matches!(outcome, DispatchOutcome::Dropped(DropReason::HttpBusy)),
        "{outcome:?}"
    );
    assert_eq!(seen.calls_of(get_service()), 1, "no second request");
    assert_eq!(engine.host_in_flight("i0"), 1);
    // The host answers: one replay, one commit; the journal serves the call.
    seen.settle("snapshot");
    let (done, failed) = engine.poll_host();
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].identity, "i0");
    assert_eq!(done[0].msg, "Fetch");
    assert_eq!(str_of(&engine, "i0", "s"), "snapshot");
    assert_eq!(
        seen.calls_of(get_service()),
        1,
        "the replay read the journal"
    );
    assert_eq!(engine.host_in_flight("i0"), 0);
    let (done, _) = engine.poll_host();
    assert!(done.is_empty(), "settled once");
}

/// Instances are isolated: one instance's suspended dispatch neither
/// blocks the other nor feeds it results (V-03).
#[test]
fn suspended_dispatches_of_two_instances_do_not_mix() {
    if skip_if_unprepared() {
        return;
    }
    let (mut engine, seen) = adopted(2);
    let (outcome, _) = engine.dispatch("i0", "Fetch", None).expect("i0");
    assert!(matches!(outcome, DispatchOutcome::InFlight));
    let (outcome, _) = engine.dispatch("i1", "Fetch", None).expect("i1");
    assert!(matches!(outcome, DispatchOutcome::InFlight));
    assert_eq!(
        (engine.host_in_flight("i0"), engine.host_in_flight("i1")),
        (1, 1)
    );
    assert_eq!(seen.calls_of(get_service()), 2, "one request per instance");
    // The first job belongs to i0: only i0 commits now.
    seen.settle("first");
    let (done, failed) = engine.poll_host();
    assert!(failed.is_empty());
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].identity, "i0");
    assert_eq!(str_of(&engine, "i0", "s"), "first");
    assert_eq!(str_of(&engine, "i1", "s"), "", "i1 is still in flight");
    seen.settle("second");
    let (done, failed) = engine.poll_host();
    assert!(failed.is_empty());
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].identity, "i1");
    assert_eq!(str_of(&engine, "i1", "s"), "second");
}

/// Releasing the engine cancels what is still in flight: a late answer has
/// no journal to land in (V-03: close, then the answer arrives).
#[test]
fn a_released_engine_cancels_its_open_jobs() {
    if skip_if_unprepared() {
        return;
    }
    let seen = Seen::default();
    {
        let mut engine = load(PROBE, 1);
        engine
            .set_host_provider(
                Box::new(FakeHost::new(&[line_service(), get_service()], &seen)),
                &grants(),
            )
            .expect("offer");
        engine.run_init().expect("init");
        let (outcome, _) = engine.dispatch("i0", "Fetch", None).expect("fetch");
        assert!(matches!(outcome, DispatchOutcome::InFlight));
        assert_eq!(seen.open.lock().unwrap().len(), 1);
    }
    assert_eq!(
        seen.open.lock().unwrap().len(),
        0,
        "the open job was cancelled"
    );
    assert_eq!(seen.cancelled.load(Ordering::SeqCst), 1);
}

/// A revocation drops what is in flight and refuses later calls by name
/// until the services are granted again (V-03: revoke).
#[test]
fn a_revoked_instance_is_refused_by_name_and_its_late_answer_is_dropped() {
    if skip_if_unprepared() {
        return;
    }
    let (mut engine, seen) = adopted(2);
    let (outcome, _) = engine.dispatch("i0", "Fetch", None).expect("fetch");
    assert!(matches!(outcome, DispatchOutcome::InFlight));
    assert_eq!(engine.revoke_host_services(Some("i0")).expect("revoke"), 1);
    assert_eq!(engine.host_in_flight("i0"), 0, "the dispatch was dropped");
    assert_eq!(engine.host_in_flight("i1"), 0);
    assert_eq!(
        seen.cancelled.load(Ordering::SeqCst),
        1,
        "the job was cancelled"
    );
    // The cancelled job is gone from the host; nothing is left to settle
    // or replay.
    assert_eq!(seen.open.lock().unwrap().len(), 0);
    let (done, failed) = engine.poll_host();
    assert!(done.is_empty() && failed.is_empty());
    assert_eq!(str_of(&engine, "i0", "s"), "");
    // Further calls are refused by name; the other instance is untouched.
    let error = engine.dispatch("i0", "Fetch", None).expect_err("refused");
    assert!(error.contains("-1103"), "{error}");
    assert!(error.contains("ac.host.denied"), "{error}");
    assert_eq!(seen.calls_of(get_service()), 1, "nothing reached the host");
    assert!(matches!(
        engine
            .dispatch("i1", "Fetch", None)
            .expect("i1 still served"),
        (DispatchOutcome::InFlight, _)
    ));
    // The grant restores the services.
    engine.grant_host_services("i0").expect("grant");
    assert!(matches!(
        engine.dispatch("i0", "Fetch", None).expect("served again"),
        (DispatchOutcome::InFlight, _)
    ));
}

/// V-04: the original `widgets/code-editor` page reads the cursor of its
/// real editor through the host table. The production editor registry is
/// the host state: a cursor the test sets is what the page's `Ln/Col`
/// cells show after a `CursorMoved` dispatch, and a move refreshes them.
#[cfg(feature = "code-editor")]
#[test]
fn the_code_editor_page_reads_the_real_cursor_through_the_host() {
    if skip_if_unprepared() {
        return;
    }
    // The page as the widget gallery had it (sha256 955d84b26fda302e1006…),
    // vendored so the case cannot pass by the live page being absent.
    let page = std::env::var("PLAN1172_CODE_EDITOR_PAGE").unwrap_or_else(|_| {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/plan1172/code-editor.at")
            .to_string_lossy()
            .into_owned()
    });
    let src = std::fs::read_to_string(&page)
        .unwrap_or_else(|error| panic!("the code-editor page is readable at {page}: {error}"));
    use auto_ui_runtime::ui::ace_ac_host::{default_grants, UiAcHostProvider};
    use auto_ui_runtime::ui::code_editor::{
        code_editor, code_editor_cursor, code_editor_dispose, code_editor_set_cursor,
        code_editor_set_text, ensure_font_system_call, storage_key, CodeEditorConfig,
    };
    // The production editor registry needs the text system initialised.
    ensure_font_system_call();
    let key = storage_key("gallery-editor");
    code_editor(&key, &CodeEditorConfig::default());
    // The registry clamps a cursor into the document: give it one.
    code_editor_set_text(
        &key,
        "alpha
bravo
charlie
delta
echo
foxtrot
golf
hotel",
    );
    assert!(code_editor_set_cursor(&key, 7, 3), "the cursor is set");
    assert_eq!(code_editor_cursor(&key), Some((7, 3, 0)));

    LOAD_SEQ.fetch_add(1, Ordering::SeqCst);
    let path = format!("code-editor-{}.at", LOAD_SEQ.load(Ordering::SeqCst));
    let mut engine = AcGuestEngine::load(&src, &path, 1, None, SourceBinding::Require)
        .unwrap_or_else(|e| panic!("the page loads as AC: {e}"));
    engine
        .set_host_provider(Box::new(UiAcHostProvider::new()), &default_grants())
        .expect("the host serves the editor");
    engine.run_init().expect("init");
    assert_eq!(int_of(&engine, "i0", "line"), 1);
    assert_eq!(int_of(&engine, "i0", "col"), 1);
    let (outcome, _) = engine
        .dispatch("i0", "CursorMoved", None)
        .expect("CursorMoved");
    assert!(matches!(outcome, DispatchOutcome::Delivered(_)));
    assert_eq!(
        int_of(&engine, "i0", "line"),
        8,
        "the page adds 1 to the host's 0-based line"
    );
    assert_eq!(int_of(&engine, "i0", "col"), 3);
    // A later move is read back again: the value is the host's, not a copy.
    assert!(code_editor_set_cursor(&key, 2, 4));
    let (outcome, _) = engine
        .dispatch("i0", "CursorMoved", None)
        .expect("CursorMoved");
    assert!(matches!(outcome, DispatchOutcome::Delivered(_)));
    assert_eq!(int_of(&engine, "i0", "line"), 3);
    assert_eq!(int_of(&engine, "i0", "col"), 4);
    assert_eq!(engine.host_provider_calls(), 4, "two calls per dispatch");
    code_editor_dispose(&key);
}

/// V-04 (files): the host's file services follow the checked grant —
/// nothing is readable before a root is granted, a read-only grant refuses
/// a write, a path outside the root is refused by name, and a granted
/// write lands in the isolated fixture only.
#[test]
fn file_services_follow_the_checked_grant_of_the_instance() {
    if skip_if_unprepared() {
        return;
    }
    use auto_host_runtime::file_session::FileWritePermissions;
    use auto_ui_runtime::ui::ace_ac_host::{default_grants, UiAcHostProvider};
    let fixture = tempfile::tempdir().expect("fixture root");
    let root = fixture.path();
    std::fs::write(root.join("note.txt"), "pinned").expect("note");
    std::fs::write(root.join("../secret.txt"), "untouched").expect("secret");
    let outside = root.parent().unwrap().join("secret.txt");

    LOAD_SEQ.fetch_add(1, Ordering::SeqCst);
    let path = format!("file-probe-{}.at", LOAD_SEQ.load(Ordering::SeqCst));
    let mut engine = AcGuestEngine::load(FILES, &path, 2, None, SourceBinding::Require)
        .unwrap_or_else(|e| panic!("the probe loads: {e}"));
    assert_eq!(
        engine.host_services(),
        [
            "auto.widget.file.read-text.v1",
            "auto.widget.file.write-text.v1"
        ]
    );
    engine
        .set_host_provider(Box::new(UiAcHostProvider::new()), &default_grants())
        .expect("the host serves files");
    engine.run_init().expect("init");

    // No grant yet: refused by name, nothing read.
    let error = engine.dispatch("i0", "Read", None).expect_err("no grant");
    assert!(error.contains("ac.host.denied"), "{error}");
    assert_eq!(str_of(&engine, "i0", "s"), "");

    // A read grant of the fixture root for i0 only.
    engine.host_grant_file_read("i0", root).expect("grant read");
    assert!(matches!(
        engine.dispatch("i0", "Read", None).expect("read"),
        (DispatchOutcome::Delivered(_), _)
    ));
    assert_eq!(str_of(&engine, "i0", "s"), "pinned");
    let error = engine
        .dispatch("i1", "Read", None)
        .expect_err("i1 has no grant");
    assert!(error.contains("ac.host.denied"), "{error}");

    // Read-only: the write is refused and creates nothing.
    let error = engine.dispatch("i0", "Write", None).expect_err("read-only");
    assert!(error.contains("ac.host.denied"), "{error}");
    assert!(!root.join("out.txt").exists());
    assert_eq!(int_of(&engine, "i0", "n"), 0, "the handler rolled back");

    // An EXISTING file is refused as well (review r1 R-01): creating or
    // replacing both need the `create` grant.
    let error = engine
        .dispatch("i0", "Overwrite", None)
        .expect_err("read-only cannot replace");
    assert!(error.contains("ac.host.denied"), "{error}");
    assert_eq!(
        std::fs::read_to_string(root.join("note.txt")).unwrap(),
        "pinned"
    );
    assert_eq!(int_of(&engine, "i0", "n"), 0);
    // Outside the root: refused by name, the file is untouched.
    let error = engine.dispatch("i0", "Outside", None).expect_err("outside");
    assert!(error.contains("ac.host.denied"), "{error}");
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "untouched");

    // A write grant: the write lands in the fixture.
    engine
        .host_grant_file_writes(
            "i0",
            root,
            FileWritePermissions {
                create: true,
                ..Default::default()
            },
        )
        .expect("grant write");
    assert!(matches!(
        engine.dispatch("i0", "Write", None).expect("write"),
        (DispatchOutcome::Delivered(_), _)
    ));
    assert_eq!(
        std::fs::read_to_string(root.join("out.txt")).unwrap(),
        "written"
    );
    assert_eq!(int_of(&engine, "i0", "n"), 1);

    // With the grant an existing file can be replaced.
    assert!(matches!(
        engine.dispatch("i0", "Overwrite", None).expect("replace"),
        (DispatchOutcome::Delivered(_), _)
    ));
    assert_eq!(
        std::fs::read_to_string(root.join("note.txt")).unwrap(),
        "OVERWRITTEN"
    );
    assert_eq!(int_of(&engine, "i0", "n"), 2);

    // Revocation takes the root away again.
    engine.host_revoke_file("i0").expect("revoke");
    let error = engine.dispatch("i0", "Read", None).expect_err("revoked");
    assert!(error.contains("ac.host.denied"), "{error}");
    std::fs::remove_file(&outside).ok();
}

/// Review r1 R-02: a replay whose path skips a call the journal holds is
/// refused by name — the effect happened, its result would be lost. The
/// control (no interleaved dispatch) commits.
#[test]
fn a_replay_that_skips_a_journaled_call_is_refused_by_name() {
    if skip_if_unprepared() {
        return;
    }
    let (mut engine, seen) = adopted_source(PATH, 1);
    assert!(matches!(
        engine.dispatch("i0", "Fetch", None).expect("fetch"),
        (DispatchOutcome::InFlight, _)
    ));
    assert_eq!(seen.calls_of(get_service()), 1, "the request was issued");
    assert!(matches!(
        engine.dispatch("i0", "Bump", None).expect("bump"),
        (DispatchOutcome::Delivered(_), _)
    ));
    seen.settle("first-answer");
    let (done, failed) = engine.poll_host();
    assert!(done.is_empty(), "nothing is published: {done:?}");
    assert_eq!(failed.len(), 1);
    assert!(
        failed[0].error.contains("ac.host.journal-mismatch"),
        "{}",
        failed[0].error
    );
    assert_eq!(str_of(&engine, "i0", "s"), "");
    assert_eq!(engine.host_in_flight("i0"), 0);

    // The control: the same handler without the interleaved write.
    let (mut engine, seen) = adopted_source(PATH, 1);
    assert!(matches!(
        engine.dispatch("i0", "Fetch", None).expect("fetch"),
        (DispatchOutcome::InFlight, _)
    ));
    seen.settle("first-answer");
    let (done, failed) = engine.poll_host();
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(done.len(), 1);
    assert_eq!(str_of(&engine, "i0", "s"), "first-answer");
    assert_eq!(
        seen.calls_of(get_service()),
        1,
        "the journal served the replay"
    );
}

/// L3: a replay that asks a journaled sequence number with other arguments
/// is refused by name.
#[test]
fn a_replay_that_changes_a_journaled_call_argument_is_refused_by_name() {
    if skip_if_unprepared() {
        return;
    }
    let (mut engine, seen) = adopted_source(PATH, 1);
    assert!(matches!(
        engine.dispatch("i0", "Fetch", None).expect("fetch"),
        (DispatchOutcome::InFlight, _)
    ));
    assert!(matches!(
        engine.dispatch("i0", "Retarget", None).expect("retarget"),
        (DispatchOutcome::Delivered(_), _)
    ));
    seen.settle("first-answer");
    let (done, failed) = engine.poll_host();
    assert!(done.is_empty());
    assert_eq!(failed.len(), 1);
    assert!(
        failed[0].error.contains("-1110") && failed[0].error.contains("ac.host.journal-mismatch"),
        "{}",
        failed[0].error
    );
    assert_eq!(str_of(&engine, "i0", "s"), "");
    assert_eq!(
        seen.calls_of(get_service()),
        1,
        "the second URL was never requested"
    );
}

/// The attempt limit: a dispatch that suspends on every replay is refused
/// by name after the limit, not replayed forever.
#[test]
fn a_dispatch_that_suspends_past_the_attempt_limit_is_refused_by_name() {
    if skip_if_unprepared() {
        return;
    }
    let (mut engine, seen) = adopted_source(&many_requests(), 1);
    assert!(matches!(
        engine.dispatch("i0", "Go", None).expect("go"),
        (DispatchOutcome::InFlight, _)
    ));
    let mut failures = Vec::new();
    for _ in 0..64 {
        seen.settle("ok");
        let (done, failed) = engine.poll_host();
        assert!(done.is_empty());
        failures.extend(failed);
    }
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(
        failures[0].error.contains("ac.host.attempt-limit"),
        "{}",
        failures[0].error
    );
    assert_eq!(engine.host_in_flight("i0"), 0);
    assert_eq!(str_of(&engine, "i0", "s"), "", "nothing committed");
}

/// Review r1 R-07: while a dispatch is suspended, a second one that would
/// leave an external effect gives way BEFORE the effect — the host is not
/// asked for the file write nor the request. A pure read still answers.
#[test]
fn a_dispatch_that_must_give_way_issues_no_external_effect() {
    if skip_if_unprepared() {
        return;
    }
    let write = file_service("auto.widget.file.write-text.v1");
    let read = file_service("auto.widget.file.read-text.v1");
    let (mut engine, seen) = adopted_source(EFFECT, 1);
    assert!(matches!(
        engine.dispatch("i0", "Fetch", None).expect("fetch"),
        (DispatchOutcome::InFlight, _)
    ));
    let (outcome, _) = engine
        .dispatch("i0", "WriteThenFetch", None)
        .expect("gives way");
    assert!(
        matches!(outcome, DispatchOutcome::Dropped(DropReason::HttpBusy)),
        "{outcome:?}"
    );
    assert_eq!(seen.calls_of(write), 0, "the file write was not issued");
    assert_eq!(
        seen.calls_of(get_service()),
        1,
        "no second request was issued"
    );
    // A read is not an effect: it answers during the suspension.
    let (outcome, _) = engine.dispatch("i0", "Read", None).expect("read");
    assert!(matches!(outcome, DispatchOutcome::Delivered(_)));
    assert_eq!(str_of(&engine, "i0", "s"), "read");
    assert_eq!(seen.calls_of(read), 1);
}
