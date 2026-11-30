//! PLAN-1073 V-B-TAURI **build lane** — builds the real Tauri app for the
//! notes fixture the same way `run_ui("tauri")` does, minus the dev server,
//! and leaves prepared executables for the window tests
//! (`tests/plan1073_tauri_window.rs`).
//!
//! Discipline (2026-11-14 build-lane ruling): cargo/npm/vite never run
//! inside a daily test body. This example is the explicit preparation entry;
//! the window tests only consume the prepared executables and refuse a stale
//! or missing preparation by name.
//!
//! Sequence: copy the fixture → `generate_ui("tauri")` with the ACE Vue lane
//! key on (frontend + IPC client + backend crate) → install → `tauri init`
//! → IPC + shell wiring → `vite build` → embed the dist (drop the dev-server
//! config) → `cargo build` the shell. Two variants:
//!
//! * `app-allowed.exe` — the generated capability (every contract command
//!   granted to window `main`);
//! * `app-denied.exe` — the same build with `allow-rename-note` and
//!   `allow-add-note` revoked: the negative control for the permission
//!   boundary and for the UI-handler → client → backend chain (the "Add"
//!   button cannot reach the backend).
//!
//! `stamp.json` binds the executables to their inputs: fixture sources,
//! generator sources, toolchain versions and the two repository commits.
//!
//! Usage: `cargo run -p auto-ui-tools --features ace-vue --example plan1073_tauri_build`

use std::path::{Path, PathBuf};
use std::process::Command;

use auto_val::AutoResult;

const OUT: &str = "target/p1073";

fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out_root = manifest.join("../../").join(OUT);
    let _ = std::fs::remove_dir_all(&out_root);
    let proj = out_root.join("proj");
    copy_dir(&manifest.join("tests/fixtures/plan1073-tauri-notes"), &proj);
    // The fixture's pac declares the plain vue render (the wiring test's
    // key-off baseline); a Tauri project declares the tauri render.
    let pac = proj.join("pac.at");
    let pac_text = std::fs::read_to_string(&pac).expect("pac.at");
    assert!(pac_text.contains("render: \"vue\""), "{pac_text}");
    std::fs::write(
        &pac,
        pac_text.replace("render: \"vue\"", "render: \"tauri\""),
    )
    .expect("pac.at");

    std::env::set_var("AUTO_UI_ACE_VUE", "1");
    let req = auto_project_model::GenerationRequest::from_descriptor(
        &auto_project_model::parse_file(&proj.join("pac.at")).expect("request descriptor"),
    );
    println!("▶ generate_ui(tauri)");
    let report = auto_ui_tools::tool_ops::generate_report_with(&req, &Default::default())
        .expect("generate_ui(tauri)");
    println!("  report: {report:?}");
    assert_eq!(
        report.frontends,
        vec!["tauri".to_string()],
        "the project declares the tauri render"
    );
    let gen = proj.join("gen");
    assert!(
        gen.join("back/rust/Cargo.toml").is_file(),
        "generate_ui(tauri) did not produce the backend crate under {}",
        gen.display()
    );

    println!("▶ install");
    let project =
        auto_ui_tools::vue::VueProject::from_workspace_with_request(&proj, &req).expect("project");
    project.materialize_ui_components().expect("ui components");
    project.npm_install().expect("npm install");
    project
        .install_shadcn_components()
        .expect("shadcn components");

    let vue_dir = proj.join("gen/front/vue");
    println!("▶ tauri init");
    auto_ui_tools::tauri::init_tauri(&vue_dir).expect("tauri init");

    println!("▶ ipc + shell wiring");
    auto_api_gen::api_gen::generate_api(&proj, "tauri").expect("ipc");
    let wiring = auto_ui_tools::tauri_backend::wire_tauri_shell(&proj)
        .expect("wire")
        .expect("the fixture declares api.at");
    println!("  wired: {} {:?}", wiring.package_name, wiring.commands);

    println!("▶ vite build");
    auto_ui_tools::pkg::exec_local("vite", &["build"], &vue_dir).expect("vite build");

    let tauri_dir = vue_dir.join("src-tauri");
    embed_dist(&tauri_dir);
    let cap_path = tauri_dir.join("capabilities/default.json");
    let allowed_cap = std::fs::read_to_string(&cap_path).expect("capability");

    println!("▶ cargo build (allowed)");
    let _ = std::fs::remove_dir_all(tauri_dir.join("target"));
    cargo_build(&tauri_dir);
    let built = exe_path(&tauri_dir);
    std::fs::copy(&built, out_root.join("app-allowed.exe")).expect("copy allowed exe");

    println!("▶ cargo build (denied: the contract command grants revoked)");
    let revoked = revoke(&revoke(&allowed_cap, "allow-rename-note"), "allow-add-note");
    std::fs::write(&cap_path, &revoked).expect("write revoked capability");
    cargo_build(&tauri_dir);
    std::fs::copy(&built, out_root.join("app-denied.exe")).expect("copy denied exe");
    std::fs::write(&cap_path, allowed_cap).expect("restore capability");

    write_stamp(&out_root, &proj).expect("stamp");
    println!("✓ prepared: {}", out_root.display());
}

/// Replace the dev-server config with the built dist so the executable is
/// self-contained (no `devUrl`, no `beforeDevCommand`).
fn embed_dist(tauri_dir: &Path) {
    let path = tauri_dir.join("tauri.conf.json");
    let mut conf: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("tauri.conf.json"))
            .expect("valid tauri.conf.json");
    let build = conf["build"].as_object_mut().expect("build section");
    build.remove("devUrl");
    build.remove("beforeDevCommand");
    build.remove("beforeBuildCommand");
    build.insert("frontendDist".into(), serde_json::json!("../dist"));
    let windows = conf["app"]["windows"].as_array_mut().expect("app.windows");
    assert!(!windows.is_empty(), "the shell declares a window");
    windows[0]["label"] = serde_json::json!("main");
    std::fs::write(&path, serde_json::to_string_pretty(&conf).unwrap()).expect("write conf");
}

fn revoke(capability: &str, grant: &str) -> String {
    let mut value: serde_json::Value = serde_json::from_str(capability).expect("capability json");
    let perms = value["permissions"].as_array_mut().expect("permissions");
    let before = perms.len();
    perms.retain(|p| p.as_str() != Some(grant));
    assert_eq!(perms.len() + 1, before, "{grant} was granted");
    serde_json::to_string_pretty(&value).unwrap()
}

fn cargo_build(tauri_dir: &Path) {
    let status = Command::new("cargo")
        .args(["build", "--manifest-path", "Cargo.toml"])
        .current_dir(tauri_dir)
        .status()
        .expect("cargo");
    assert!(status.success(), "cargo build of the Tauri shell failed");
}

fn exe_path(tauri_dir: &Path) -> PathBuf {
    let candidates: Vec<PathBuf> = std::fs::read_dir(tauri_dir.join("target/debug"))
        .expect("target/debug")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("exe"))
        .collect();
    assert_eq!(
        candidates.len(),
        1,
        "exactly one shell executable: {candidates:?}"
    );
    candidates[0].clone()
}

fn sha256(path: &Path) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(std::fs::read(path).expect("read for hash"));
    format!("{:x}", hasher.finalize())
}

fn dir_hashes(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read_dir")
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            dir_hashes(root, &path, out);
        } else {
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, sha256(&path)));
        }
    }
}

fn tool_version(args: &[&str]) -> String {
    Command::new(args[0])
        .args(&args[1..])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn head_commit(dir: &Path) -> String {
    Command::new("git")
        .args(["-C", &dir.to_string_lossy(), "rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn write_stamp(out_root: &Path, proj: &Path) -> AutoResult<()> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut inputs = Vec::new();
    let fixture = manifest.join("tests/fixtures/plan1073-tauri-notes");
    dir_hashes(&fixture, &fixture, &mut inputs);
    let mut sources = Vec::new();
    for rel in [
        "src/tauri.rs",
        "src/tauri_backend.rs",
        "src/tool_ops.rs",
        "tests/plan1073_tauri_window.mjs",
        "examples/plan1073_tauri_build.rs",
        "src/vue.rs",
        "src/pkg.rs",
        "src/lib.rs",
    ] {
        sources.push((rel.to_string(), sha256(&manifest.join(rel))));
    }
    let lang = manifest.join("../../../auto-lang");
    for rel in [
        "crates/auto-lang-core/src/trans/rust.rs",
        "crates/auto-generation-core/src/shared_generation.rs",
        "crates/auto-api-gen/src/api_gen.rs",
        "crates/auto-lang-core/src/api/targets/tauri.rs",
    ] {
        sources.push((format!("auto-lang/{rel}"), sha256(&lang.join(rel))));
    }
    // What the generators wrote for this project: the window tests re-check
    // these on disk, so a prepared executable cannot outlive its own sources.
    let mut generated = Vec::new();
    let mut crate_files = Vec::new();
    dir_hashes(
        &proj.join("gen/back/rust"),
        &proj.join("gen/back/rust"),
        &mut crate_files,
    );
    generated.extend(
        crate_files
            .into_iter()
            .map(|(name, hash)| (format!("gen/back/rust/{name}"), hash)),
    );
    for rel in [
        "src/lib/api.ts",
        "src-tauri/src/commands.rs",
        "src-tauri/src/lib.rs",
        "src-tauri/build.rs",
        "src-tauri/Cargo.toml",
        "src-tauri/tauri.conf.json",
        "src-tauri/capabilities/default.json",
    ] {
        let path = proj.join("gen/front/vue").join(rel);
        generated.push((format!("gen/front/vue/{rel}"), sha256(&path)));
    }
    let stamp = serde_json::json!({
        "schema_version": 1,
        "plan": "PLAN-1073",
        "fixture": inputs,
        "sources": sources,
        "generated": generated,
        "toolchain": {
            "rustc": tool_version(&["rustc", "--version"]),
            "cargo": tool_version(&["cargo", "--version"]),
            "node": tool_version(&["node", "--version"]),
        },
        "commits": {
            "auto-ui": head_commit(&manifest.join("../..")),
            "auto-lang": head_commit(&lang),
        },
        "executables": {
            "app-allowed.exe": sha256(&out_root.join("app-allowed.exe")),
            "app-denied.exe": sha256(&out_root.join("app-denied.exe")),
        },
        "project": proj.to_string_lossy(),
    });
    let text = serde_json::to_string_pretty(&stamp).map_err(|e| e.to_string())?;
    std::fs::write(out_root.join("stamp.json"), text + "\n").map_err(|e| e.to_string())?;
    Ok(())
}

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).expect("create dir");
    for entry in std::fs::read_dir(src).expect("read_dir").flatten() {
        let to = dst.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), &to).expect("copy");
        }
    }
}
