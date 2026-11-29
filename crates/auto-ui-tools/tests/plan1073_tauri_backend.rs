//! PLAN-1073 (T-02): the Tauri backend is a real, transactional crate and the
//! Tauri shell is wired to it.
//!
//! Before this plan `tauri_backend.rs` emitted a hardcoded placeholder crate
//! (`getuser`/`listusers`, package `api-example-backend`), the shell's
//! dependency pointed at `../../rust` (never the generated crate), the
//! commands redefined the contract types, and a backend failure was printed
//! as a warning. These tests pin the closed behavior on the real fixture
//! contract (`tests/fixtures/plan1073-tauri-notes`) and on a real example
//! (`examples/ui/013-todo`).
use std::path::{Path, PathBuf};

use auto_ui_tools::tauri_backend::{
    generate_tauri_backend, plan_tauri_backend, tauri_backend_dir, wire_tauri_shell,
};

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fixture() -> PathBuf {
    manifest_dir().join("tests/fixtures/plan1073-tauri-notes")
}

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap().flatten() {
        let to = dst.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), &to).unwrap();
        }
    }
}

fn temp_project(tag: &str) -> PathBuf {
    // The leaf directory is the project name (it names the backend crate);
    // the parent keeps concurrent test runs apart.
    let dir = std::env::temp_dir()
        .join(format!("p1073-{}", std::process::id()))
        .join(tag);
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&fixture(), &dir);
    dir
}

/// `(relative path, bytes)` of every file under `dir`, sorted.
fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let rel = entry
                .path()
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if entry.path().is_dir() {
                walk(&entry.path(), base, out);
            } else {
                out.push((rel, std::fs::read(entry.path()).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

const EXPECTED_COMMANDS: [&str; 5] = [
    "list_notes",
    "add_note",
    "rename_note",
    "sum_ids",
    "note_ticks",
];

/// The real backend crate for the fixture contract.
#[test]
fn p1073_backend_crate_is_generated_from_the_contract() {
    let ws = temp_project("gen");
    let plan = generate_tauri_backend(&ws)
        .expect("generation ok")
        .expect("the fixture declares api.at");
    assert_eq!(plan.commands, EXPECTED_COMMANDS);
    // The crate is named after the project directory.
    assert_eq!(plan.package_name, "gen-back");
    assert_eq!(plan.lib_ident, "gen_back");

    let crate_dir = tauri_backend_dir(&ws);
    let read = |rel: &str| std::fs::read_to_string(crate_dir.join(rel)).unwrap();
    for rel in [
        "Cargo.toml",
        "generation.json",
        "src/lib.rs",
        "src/types.rs",
        "src/api.rs",
        "src/api_impl.rs",
        "src/db.rs",
    ] {
        assert!(crate_dir.join(rel).is_file(), "{rel} missing");
    }

    // One definition of the contract type: the transpiled modules re-export it.
    let types = read("src/types.rs");
    assert!(types.contains("Serialize, Deserialize"), "{types}");
    assert!(types.contains("pub struct Note {"), "{types}");
    assert!(types.contains("pub id: i64,"), "a2r storage view: {types}");
    let api_impl = read("src/api_impl.rs");
    assert!(
        api_impl.contains("pub use crate::types::Note;"),
        "{api_impl}"
    );
    assert!(!api_impl.contains("pub struct Note"), "{api_impl}");
    assert!(
        !api_impl.contains("#[api("),
        "HTTP metadata is not code: {api_impl}"
    );

    // The adapter is shaped like the commands and bridges to the a2r bodies.
    let api = read("src/api.rs");
    assert!(
        api.contains("pub fn add_note(note_title: String) -> Note {"),
        "{api}"
    );
    assert!(
        api.contains("api_impl::add_note(note_title.as_str())"),
        "{api}"
    );
    assert!(
        api.contains("pub fn rename_note(note_id: i32, note_title: String) -> Option<Note> {"),
        "{api}"
    );
    assert!(api.contains("note_id as i64"), "{api}");
    assert!(
        api.contains("pub fn sum_ids(ids: Vec<i32>) -> i32 {"),
        "{api}"
    );
    assert!(
        api.contains("pub fn note_ticks() -> impl futures::Stream<Item = Note> + Send {"),
        "{api}"
    );
    assert!(
        !api.contains("getuser"),
        "the hardcoded placeholder is gone: {api}"
    );

    // Dependencies follow what the transpiled code uses.
    let cargo = read("Cargo.toml");
    assert!(cargo.contains("name = \"gen-back\""), "{cargo}");
    assert!(
        cargo.contains("once_cell = \"1\"") && cargo.contains("futures = \"0.3\""),
        "{cargo}"
    );
    assert!(cargo.contains("async-stream = \"0.3\""), "{cargo}");

    // The receipt identifies the inputs and the commands.
    let receipt: serde_json::Value = serde_json::from_str(&read("generation.json")).unwrap();
    assert_eq!(receipt["commands"], serde_json::json!(EXPECTED_COMMANDS));
    let hash = |p: &Path| {
        format!(
            "{:x}",
            auto_api_gen::api_gen::fnv1a(&std::fs::read(p).unwrap())
        )
    };
    assert_eq!(
        receipt["source_hashes"]["api"],
        hash(&ws.join("src/back/api.at"))
    );
    assert_eq!(
        receipt["source_hashes"]["db"],
        hash(&ws.join("src/back/db.at"))
    );

    std::fs::remove_dir_all(&ws).unwrap();
}

/// A failure anywhere in planning is a named error that writes nothing: the
/// previous crate survives byte for byte, and a repaired source regenerates
/// the very same crate.
#[test]
fn p1073_backend_failure_keeps_the_previous_crate() {
    let ws = temp_project("tx");
    generate_tauri_backend(&ws)
        .unwrap()
        .expect("first generation");
    let good = snapshot(&tauri_backend_dir(&ws));
    let api_at = ws.join("src/back/api.at");
    let good_api = std::fs::read_to_string(&api_at).unwrap();

    // (a) A contract that does not parse.
    std::fs::write(&api_at, "pub fn broken( {\n").unwrap();
    let e1 = generate_tauri_backend(&ws)
        .err()
        .expect("parse failure refused")
        .to_string();
    assert!(e1.contains("tauri.backend.api-parse"), "{e1}");
    assert!(e1.contains("nothing was written"), "{e1}");
    assert_eq!(
        snapshot(&tauri_backend_dir(&ws)),
        good,
        "old crate untouched"
    );

    // (b) A companion module claiming a generator-owned name is refused by
    // name — a different failure class, same guarantee.
    std::fs::write(&api_at, &good_api).unwrap();
    std::fs::write(
        ws.join("src/back/types.at"),
        "pub fn helper() int { return 1 }\n",
    )
    .unwrap();
    let e2 = generate_tauri_backend(&ws)
        .err()
        .expect("reserved module refused")
        .to_string();
    assert!(
        e2.contains("tauri.backend.module-reserved: `types.at`"),
        "{e2}"
    );
    assert_eq!(
        snapshot(&tauri_backend_dir(&ws)),
        good,
        "old crate untouched"
    );
    std::fs::remove_file(ws.join("src/back/types.at")).unwrap();

    // No stage or retired copy is left behind by a failure.
    let back = ws.join("gen/back");
    let leftovers: Vec<String> = std::fs::read_dir(&back)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n != "rust")
        .collect();
    assert_eq!(
        leftovers,
        Vec::<String>::new(),
        "no rust.pending / rust.old-*"
    );

    // (c) The repaired source regenerates the identical crate (no timestamps).
    std::fs::write(&api_at, &good_api).unwrap();
    generate_tauri_backend(&ws).unwrap().expect("regeneration");
    assert_eq!(
        snapshot(&tauri_backend_dir(&ws)),
        good,
        "deterministic regeneration"
    );
    std::fs::remove_dir_all(&ws).unwrap();
}

/// Without a backend contract there is nothing to generate: no crate is
/// written and an existing one is left alone.
#[test]
fn p1073_backend_without_contract_is_a_noop() {
    let ws = temp_project("noop");
    std::fs::remove_dir_all(ws.join("src/back")).unwrap();
    assert!(generate_tauri_backend(&ws).unwrap().is_none());
    assert!(!tauri_backend_dir(&ws).exists());
    std::fs::remove_dir_all(&ws).unwrap();
}

/// A reserved or invalid companion module name is refused before writing.
#[test]
fn p1073_backend_refuses_reserved_companion_modules() {
    let ws = temp_project("reserved");
    std::fs::write(
        ws.join("src/back/types.at"),
        "pub fn helper() int { return 1 }\n",
    )
    .unwrap();
    let e = generate_tauri_backend(&ws)
        .err()
        .expect("reserved module refused")
        .to_string();
    assert!(
        e.contains("tauri.backend.module-reserved: `types.at`"),
        "{e}"
    );
    assert!(!tauri_backend_dir(&ws).exists(), "nothing written: {e}");
    std::fs::remove_dir_all(&ws).unwrap();
}

/// Real corpus: the 013-todo example's backend plans into the same shape
/// (state store, record returns, an optional record).
#[test]
fn p1073_backend_plans_a_real_example() {
    let root = manifest_dir().join("../../examples/ui/013-todo");
    let plan = plan_tauri_backend(&root)
        .expect("013-todo plans")
        .expect("013-todo declares api.at");
    assert_eq!(
        plan.commands,
        [
            "list_todos",
            "create_todo",
            "update_todo",
            "delete_todo",
            "remove_completed"
        ]
    );
    let api = &plan
        .files
        .iter()
        .find(|(p, _)| p == "src/api.rs")
        .expect("adapter")
        .1;
    assert!(
        api.contains("pub fn update_todo(id: i32, text: String, done: bool) -> Option<Todo> {"),
        "{api}"
    );
    assert!(
        api.contains("api_impl::update_todo(id as i64, text.as_str(), done)"),
        "{api}"
    );
    let db = &plan
        .files
        .iter()
        .find(|(p, _)| p == "src/db.rs")
        .expect("db")
        .1;
    assert!(db.contains("static TODOS: Lazy<Mutex<Vec<Todo>>>"), "{db}");
}

// ---------------------------------------------------------------------------
// Shell wiring
// ---------------------------------------------------------------------------

/// `src-tauri/Cargo.toml` as `tauri-cli 2.13.0 init --ci` writes it (captured
/// from a real init on 2026-11-30).
const INIT_CARGO_TOML: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\ndescription = \"A Tauri App\"\nauthors = [\"you\"]\nlicense = \"\"\nrepository = \"\"\nedition = \"2024\"\nrust-version = \"1.92\"\n\n[lib]\nname = \"app_lib\"\ncrate-type = [\"staticlib\", \"cdylib\", \"rlib\"]\n\n[build-dependencies]\ntauri-build = { version = \"2.8.0\" }\n\n[dependencies]\nserde_json = \"1.0\"\nserde = { version = \"1.0\", features = [\"derive\"] }\nlog = \"0.4\"\ntauri = { version = \"2.13.0\" }\ntauri-plugin-log = \"2\"\n";

/// `src-tauri/src/lib.rs` as `tauri init` writes it.
const INIT_LIB_RS: &str = "#[cfg_attr(mobile, tauri::mobile_entry_point)]\npub fn run() {\n  tauri::Builder::default()\n    .setup(|app| {\n      if cfg!(debug_assertions) {\n        app.handle().plugin(\n          tauri_plugin_log::Builder::default()\n            .level(log::LevelFilter::Info)\n            .build(),\n        )?;\n      }\n      Ok(())\n    })\n    .run(tauri::generate_context!())\n    .expect(\"error while building tauri application\");\n}\n";

/// `src-tauri/capabilities/default.json` as `tauri init` writes it.
const INIT_CAPABILITY: &str = "{\n  \"$schema\": \"../gen/schemas/desktop-schema.json\",\n  \"identifier\": \"default\",\n  \"description\": \"enables the default permissions\",\n  \"windows\": [\n    \"main\"\n  ],\n  \"permissions\": [\n    \"core:default\"\n  ]\n}\n";

fn init_shell(ws: &Path) -> PathBuf {
    let tauri = ws.join("gen/front/vue/src-tauri");
    std::fs::create_dir_all(tauri.join("src")).unwrap();
    std::fs::create_dir_all(tauri.join("capabilities")).unwrap();
    std::fs::write(tauri.join("Cargo.toml"), INIT_CARGO_TOML).unwrap();
    std::fs::write(tauri.join("src/lib.rs"), INIT_LIB_RS).unwrap();
    std::fs::write(
        tauri.join("build.rs"),
        "fn main() {\n  tauri_build::build()\n}\n",
    )
    .unwrap();
    std::fs::write(tauri.join("capabilities/default.json"), INIT_CAPABILITY).unwrap();
    tauri
}

/// The IPC half of the wire (auto-api-gen) agrees with the backend half.
#[test]
fn p1073_ipc_client_and_commands_match_the_backend_contract() {
    let ws = temp_project("ipc");
    auto_api_gen::api_gen::generate_api(&ws, "tauri").expect("ipc generation");
    let tauri = ws.join("gen/front/vue/src-tauri");

    let commands = std::fs::read_to_string(tauri.join("src/commands.rs")).unwrap();
    // `api::<fn>` resolves inside the commands module.
    assert!(commands.starts_with("use crate::api;\n"), "{commands}");
    // Types are re-exported from the backend crate, not redefined.
    assert!(
        commands.contains("pub use ipc_back::types::Note;"),
        "{commands}"
    );
    assert!(!commands.contains("pub struct Note"), "{commands}");
    // The prefix-optional return is real Rust.
    assert!(
        commands.contains("pub fn rename_note(note_id: i32, note_title: String) -> Option<Note> {"),
        "{commands}"
    );
    // The stream command consumes the adapter as a `futures::Stream`.
    assert!(
        commands.contains("while let Some(item) = items.next().await {"),
        "{commands}"
    );
    assert!(
        commands.contains("let _ = on_event.send(serde_json::json!(item));"),
        "Tauri 2.13 Channel API is `send`: {commands}"
    );
    assert!(!commands.contains("for item in api::"), "{commands}");
    assert!(
        commands
            .contains("generate_handler![list_notes, add_note, rename_note, sum_ids, note_ticks,]"),
        "{commands}"
    );

    let client = std::fs::read_to_string(ws.join("gen/front/vue/src/lib/api.ts")).unwrap();
    assert!(
        client.contains("import { invoke, Channel } from '@tauri-apps/api/core';"),
        "{client}"
    );
    // camelCase IPC keys (Tauri 2 resolves them against snake_case params).
    assert!(
        client.contains("invoke('add_note', { noteTitle: note_title })"),
        "{client}"
    );
    assert!(
        client.contains("invoke('rename_note', { noteId: note_id, noteTitle: note_title })"),
        "{client}"
    );
    assert!(
        client.contains("export function note_ticks(onEvent: Channel<Note>): Promise<void> {"),
        "{client}"
    );
    std::fs::remove_dir_all(&ws).unwrap();
}

/// The shell is bound to the generated backend by a path that resolves, the
/// command permissions follow the contract, and wiring is idempotent.
#[test]
fn p1073_shell_wiring_binds_the_generated_backend() {
    let ws = temp_project("shell");
    auto_api_gen::api_gen::generate_api(&ws, "tauri").expect("ipc generation");
    let tauri = init_shell(&ws);

    // Negative control: commands exist but the backend does not (its
    // generation failed) — wiring refuses instead of producing a shell that
    // cannot compile.
    let e = wire_tauri_shell(&ws)
        .err()
        .expect("missing backend refused")
        .to_string();
    assert!(e.contains("tauri.shell.backend-missing"), "{e}");
    assert_eq!(
        std::fs::read_to_string(tauri.join("Cargo.toml")).unwrap(),
        INIT_CARGO_TOML,
        "nothing written on refusal"
    );

    generate_tauri_backend(&ws).unwrap().expect("backend");
    let wiring = wire_tauri_shell(&ws).unwrap().expect("wired");
    assert_eq!(wiring.commands, EXPECTED_COMMANDS);

    // The dependency path resolves to the generated crate (the pre-1073
    // `../../rust` / `../../../back/rust` lines never did).
    let cargo = std::fs::read_to_string(tauri.join("Cargo.toml")).unwrap();
    let dep_line = cargo
        .lines()
        .find(|l| l.starts_with("shell-back = "))
        .expect("backend dependency");
    let rel = dep_line
        .split("path = \"")
        .nth(1)
        .unwrap()
        .trim_end_matches("\" }")
        .trim_end_matches('"');
    let resolved = tauri
        .join(rel)
        .canonicalize()
        .expect("dependency path resolves");
    assert_eq!(resolved, tauri_backend_dir(&ws).canonicalize().unwrap());
    assert!(
        cargo.contains("futures = \"0.3\""),
        "stream commands need futures: {cargo}"
    );
    assert!(
        cargo.contains("tauri = { version = \"2.13.0\" }"),
        "init deps kept: {cargo}"
    );

    let lib = std::fs::read_to_string(tauri.join("src/lib.rs")).unwrap();
    assert!(
        lib.starts_with("mod commands;\nuse shell_back::api;\n\n"),
        "{lib}"
    );
    assert!(
        lib.contains("commands::register_commands(tauri::Builder::default())"),
        "{lib}"
    );

    let build = std::fs::read_to_string(tauri.join("build.rs")).unwrap();
    assert!(build.contains("tauri_build::AppManifest::new()"), "{build}");
    assert!(
        build.contains(".commands(&[\"list_notes\", \"add_note\", \"rename_note\", \"sum_ids\", \"note_ticks\"])"),
        "{build}"
    );

    let capability = std::fs::read_to_string(tauri.join("capabilities/default.json")).unwrap();
    let cap: serde_json::Value = serde_json::from_str(&capability).unwrap();
    assert_eq!(cap["windows"], serde_json::json!(["main"]));
    let perms = cap["permissions"].as_array().unwrap();
    assert!(
        perms.contains(&serde_json::json!("core:default")),
        "{capability}"
    );
    for command in EXPECTED_COMMANDS {
        assert!(
            perms.contains(&serde_json::json!(format!(
                "allow-{}",
                command.replace('_', "-")
            ))),
            "{command} not granted: {capability}"
        );
    }
    assert_eq!(perms.len(), 1 + EXPECTED_COMMANDS.len(), "{capability}");

    // Re-wiring changes nothing.
    let before = snapshot(&tauri);
    wire_tauri_shell(&ws).unwrap().expect("re-wired");
    assert_eq!(snapshot(&tauri), before, "wiring is idempotent");

    // A shell carrying the pre-1073 wiring converges to the same bytes.
    std::fs::write(
        tauri.join("Cargo.toml"),
        INIT_CARGO_TOML.replace(
            "[dependencies]\n",
            "[dependencies]\napi-server = { path = \"../../rust\" }\n",
        ),
    )
    .unwrap();
    std::fs::write(tauri.join("src/lib.rs"), INIT_LIB_RS).unwrap();
    wire_tauri_shell(&ws)
        .unwrap()
        .expect("re-wired over stale shell");
    assert_eq!(snapshot(&tauri), before, "stale wiring is replaced");

    // Without commands (no contract) there is nothing to wire.
    std::fs::remove_file(tauri.join("src/commands.rs")).unwrap();
    assert!(wire_tauri_shell(&ws).unwrap().is_none());

    std::fs::remove_dir_all(&ws).unwrap();
}

/// Review F-1: a contract type that is not a record (enum, alias, fieldless)
/// is refused by name before anything is written — the type emitter would
/// otherwise produce an empty struct beside the real definition and the
/// failure would only surface in `tauri dev`.
#[test]
fn p1073_backend_refuses_non_record_contract_types() {
    let ws = temp_project("enum");
    let api_at = ws.join("src/back/api.at");
    let mut api = std::fs::read_to_string(&api_at).unwrap();
    api.push_str(
        "\npub enum Status { Todo, Done }\n\npub fn status_of(note_id int) Status {\n    return Status.Todo\n}\n",
    );
    std::fs::write(&api_at, api).unwrap();
    let e = generate_tauri_backend(&ws)
        .err()
        .expect("non-record type refused")
        .to_string();
    assert!(
        e.contains("tauri.backend.type-shape: contract type `Status`"),
        "{e}"
    );
    assert!(e.contains("nothing was written"), "{e}");
    assert!(!tauri_backend_dir(&ws).exists(), "nothing written: {e}");
    std::fs::remove_dir_all(ws.parent().unwrap()).unwrap();
}
