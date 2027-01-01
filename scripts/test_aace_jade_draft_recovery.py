"""Verify auto-jade 35 path predicates and exit-86 separate-process draft crash recovery
against actual compiled AACE AAV, AAC Release, and AA2R Release artifacts."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

UI_SCRIPTS = Path(__file__).resolve().parent
LANG_SCRIPTS = UI_SCRIPTS.parents[1] / "auto-lang/scripts"
for p in (UI_SCRIPTS, LANG_SCRIPTS):
    if str(p) not in sys.path:
        sys.path.insert(0, str(p))

import aace_link
from aace_app_package import resolve_app
from aace_store_ir import Program
from aace_store_compile import bindings, emit_store
from aace_app_ir import partition
from aace_app_codegen import vm_source


PROBE_MAIN = r'''
fn run_path_matrix() {
    let workspace = ["", "index.ad", "笔记/标题 1.ad", "tree/folder/notes.ad"];
    let external = [r"D:\notes.ad", "d:/notes.ad", r"Z:\笔记\同 名.ad", "a:/文档.ad",
                    "/home/alice/file.ad", "/文档/a:b.ad", r"C:/one\two.ad"];
    let rejected = [r"D:relative.ad", "d:", "D:/", r"C:\", r"Z:\dir\", r"7:\abc.ad",
                    "文:/a.ad", r":\file.ad", "D::/abc.ad", r"\notes.ad", r"\\server\share\test.ad",
                    "bad\nname.ad", "D:/a\nnew.ad", "/home/a\rb.ad", "D:/bad\tname.ad",
                    "D:/doc.ad:stream", "D:/bad?.ad", "D:/a|b.ad", "D:/a*b.ad",
                    "D:/a\"b.ad", "D:/a<b.ad", "D:/a>b.ad", "../escape.ad", "foo/bar:1"];
    let mut app = App::default();
    assert!(app.initialize(), "initialize failed");
    let mut failed = 0usize;
    for (cases, expected) in [
        (&workspace[..], (false, false, true)),
        (&external[..], (true, true, false)),
        (&rejected[..], (false, false, false)),
    ] {
        for &s in cases {
            let ext = app.query___SYM_EXT__(vec![serde_json::Value::String(s.to_owned())]).as_bool().unwrap();
            let valid_ext = app.query___SYM_VALID_EXT__(vec![serde_json::Value::String(s.to_owned())]).as_bool().unwrap();
            let valid_ws = app.query___SYM_VALID_WS__(vec![serde_json::Value::String(s.to_owned())]).as_bool().unwrap();
            let got = (ext, valid_ext, valid_ws);
            if got != expected {
                failed += 1;
                eprintln!("{s:?} got {got:?} expected {expected:?}");
            }
        }
    }
    assert_eq!(failed, 0, "path predicate failures");
    println!("PASS paths workspace={} external={} rejected={}", workspace.len(), external.len(), rejected.len());
}

fn run_crash_recovery() {
    use auto_ui_runtime::ui::code_editor::core::*;
    use std::{env, fs, process};

    let wd = env::current_dir().unwrap();
    let source = wd.join("first.ad");
    let data = wd.join("user-data");
    let original = "# 文档 📗\n\n原文不可改变。\n";
    let draft = "# 文档 📗\n\n崩溃前未存盘的内容。\n";
    let stage = env::var("JADE_RECOVERY_PROBE_STAGE").unwrap_or_default();

    if stage.is_empty() {
        assert!(!source.exists() && !data.exists(), "use an empty working directory");
        fs::create_dir(&data).unwrap();
        fs::write(&source, original).unwrap();
        for (phase, expected) in [("edit", 86), ("recover", 0)] {
            let status = process::Command::new(env::current_exe().unwrap())
                .env("JADE_RECOVERY_PROBE_STAGE", phase)
                .env("AUTO_OPEN_PATH", &source)
                .env("AUTO_JADE_DATA_DIR", &data)
                .env_remove("AUTO_JADE_WORKSPACE")
                .env_remove("AUTO_PROJECT_DIR")
                .status().unwrap();
            assert_eq!(status.code(), Some(expected), "phase {phase}");
            assert_eq!(fs::read(&source).unwrap(), original.as_bytes(), "original mutated in {phase}");
            assert!(!wd.join(".auto-jade").exists(), "draft dir leaked next to source in {phase}");
        }
        println!("PASS separate-process exit-86 draft recovery, source byte-identical");
        run_path_matrix();
        return;
    }

    assert_eq!(env::var_os("AUTO_JADE_DATA_DIR").unwrap(), data.as_os_str());
    assert_eq!(env::var_os("AUTO_OPEN_PATH").unwrap(), source.as_os_str());
    let mut app = App::new();
    assert_eq!(app.model["editor_store_standalone_mode"], true, "expected standalone mode");
    assert_eq!(app.model["editor_store_src_show"], true, "expected src_show");
    assert_eq!(app.model["editor_store_active_body"].as_str(), Some(original), "original body mismatch");

    if stage == "edit" {
        let key = app.model["editor_store_active_key"].as_str().unwrap().to_owned();
        let changed = std::sync::Arc::new(std::sync::Mutex::new(None));
        let capture = changed.clone();
        let _view = Component::view(&app).map_msg(move |event| {
            if matches!(event, AppMsg::SrcEdit(_)) {
                *capture.lock().unwrap() = Some(event.clone());
            }
            event
        });
        let change = changed.lock().unwrap().clone().expect("missing CodeEditor SrcEdit on_change");
        let _editor = auto_ui_runtime::ui::code_editor::iced::CodeEditor::<AppMsg>::new(
            &storage_key(&key), &CodeEditorConfig::default());
        assert!(code_editor_set_text(&key, original));
        assert_eq!(code_editor_text(&key).as_deref(), Some(original));
        assert!(code_editor_set_text(&key, draft));
        assert!(app.handle(change), "SrcEdit handle failed");
        assert_eq!(app.model["editor_store_active_dirty"], true, "expected dirty after edit");
        assert_eq!(app.model["editor_store_active_body"].as_str(), Some(draft), "active_body not updated");
        let tab_idx = app.model["editor_store_tab"].as_u64().unwrap() as usize;
        let tab = &app.model["editor_store_tabs"][tab_idx];
        println!("checkpoint doc={} seq={} state={} note={} error={}",
            tab["doc_id"], tab["draft_seq"], tab["draft_state"],
            app.model["editor_store_save_note"], app.model["editor_store_draft_error_msg"]);
        assert_eq!(tab["draft_state"].as_str(), Some("saved"));
        assert_eq!(tab["draft_seq"].as_i64(), Some(1));
        let doc = tab["doc_id"].as_str().unwrap();
        assert!(doc.starts_with('x'), "expected external doc id, got {doc}");
        let root = data.join("drafts/x1").join(doc);
        assert_eq!(fs::read(root.join("c00001.body")).unwrap(), draft.as_bytes());
        assert_eq!(fs::read(root.join("c00001.orig")).unwrap(), original.as_bytes());
        let meta = fs::read_to_string(root.join("c00001.meta")).unwrap();
        assert!(meta.lines().any(|line| line == "src_kind=external"), "meta missing src_kind=external: {meta}");
        // Hard crash without save, close event, or destructor flush.
        process::exit(86);
    }

    assert_eq!(stage, "recover");
    assert_eq!(app.model["editor_store_recover_hint"].as_i64(), Some(1), "expected 1 pending draft");
    assert!(app.handle(AppMsg::RecoverOpen), "RecoverOpen failed");
    assert_eq!(app.model["recover_open"], true);
    let rows = app.model["recover_rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "expected 1 recover row, got {rows:?}");
    let row = rows[0].clone();
    let doc = row["doc"].as_str().unwrap();
    assert!(doc.starts_with('x'));
    assert_eq!(row["seq"].as_i64(), Some(1));
    assert_eq!(std::path::Path::new(row["path"].as_str().unwrap()), source);
    let count = app.model["editor_store_tabs"].as_array().unwrap().len();
    assert!(app.handle(AppMsg::RecoverCopy(row["ckey"].as_str().unwrap().to_owned())), "RecoverCopy failed");
    assert_eq!(app.model["editor_store_tabs"].as_array().unwrap().len(), count + 1);
    assert_eq!(app.model["editor_store_active_path"].as_str(), Some(""));
    assert_eq!(app.model["editor_store_active_dirty"], true);
    assert_eq!(app.model["editor_store_active_body"].as_str(), Some(draft));
    let tab_idx = app.model["editor_store_tab"].as_u64().unwrap() as usize;
    let copy = &app.model["editor_store_tabs"][tab_idx];
    assert_eq!(copy["recover_src_doc"].as_str(), Some(doc));
    assert_eq!(copy["recover_src_seq"].as_i64(), Some(1));
    assert_eq!(fs::read(&source).unwrap(), original.as_bytes());
    println!("Recovered independent dirty copy doc={doc} bytes={}", draft.len());
}
'''


def build_and_run(jade_root: Path, build_dir: Path, backend: str, target: Path, vm_src: Path, out: Path):
    pkg = resolve_app(jade_root)
    p = Program(pkg)
    groups, _ = zip(*partition(p))
    # Locate the exact compiled predicate symbols
    sym_ext = p.names["editor_store", "tab_is_external"].symbol
    sym_valid_ext = p.names["back.drafts", "d_valid_src_ext"].symbol
    sym_valid_ws = p.names["back.drafts", "d_valid_src"].symbol

    code_dir = build_dir / "code"
    if backend == "aav":
        abcs = [code_dir / f"u{i}" / "main.abc" for i in range(len(groups))]
        runtime_rs = bindings(p, groups, "aav") + vm_source(vm_src, abcs)
        obj = None
    elif backend == "aac":
        units_rs = "".join(
            f"mod abc{i} {{\n" + (code_dir / f"u{i}" / "mod.rs").read_text(encoding="utf-8") + "\n}\n"
            for i in range(len(groups))
        )
        runtime_rs = (
            bindings(p, groups, "aac")
            + '\n#[cfg(target_os = "linux")]\n#[unsafe(no_mangle)]\npub extern "C" fn mn_typed_trap(code: i32) -> ! { std::process::exit(101); }\n'
            + units_rs
        )
        obj = code_dir / "libapp.a"
    else:
        units_rs = "".join(
            f"mod abc{i} {{\n" + (code_dir / f"u{i}" / "mod.rs").read_text(encoding="utf-8") + "\n}\n"
            for i in range(len(groups))
        )
        runtime_rs = bindings(p, groups, "aa2r") + units_rs
        obj = None

    # Ensure query methods exist for the 3 predicates
    extra_queries = []
    for fn_obj in (
        p.names["editor_store", "tab_is_external"],
        p.names["back.drafts", "d_valid_src_ext"],
        p.names["back.drafts", "d_valid_src"],
    ):
        qname = f"fn query_{fn_obj.symbol}("
        if qname not in runtime_rs:
            unit, entry = next((u, l + 2) for u, g in enumerate(groups) for l, idx in enumerate(g) if p.functions[idx] == fn_obj)
            call_expr = f"vm::run_abc({unit}, {entry}, &[arg(args[0].clone())])" if backend == "aav" else f"abc{unit}::{fn_obj.symbol}(arg(args[0].clone()))"
            extra_queries.append(
                f"impl App {{ pub fn query_{fn_obj.symbol}(&self, args: Vec<V>) -> V {{\n"
                f"  heap(|a| a.load(&self.model, &self.db));\n"
                f"  let h = {call_expr};\n"
                f"  heap(|a| a.get(h).cloned().unwrap_or(V::Null))\n"
                f"}} }}\n"
            )

    source = Path(pkg["entry"]).read_text(encoding="utf-8")
    component, _ = emit_store(source, pkg)
    probe_code = (
        PROBE_MAIN
        .replace("__SYM_EXT__", sym_ext)
        .replace("__SYM_VALID_EXT__", sym_valid_ext)
        .replace("__SYM_VALID_WS__", sym_valid_ws)
    )
    app_rs = (
        runtime_rs + "\n" + "".join(extra_queries)
        + '\n#[allow(unused_imports)]\nuse crate::{storage_get, storage_set, clipboard_get, clipboard_set};\n'
        + 'pub const PACKAGE_ID: &str = "auto-jade";\n'
        + 'pub const TITLE: &str = "AutoJade";\n'
        + 'pub const VERSION: &str = "0.6.2";\n'
        + 'pub const WINDOW: &str = "";\n'
        + component + "\n"
        + "pub fn run_probe() { run_crash_recovery(); }\n"
        + probe_code
    )

    if out.exists():
        shutil.rmtree(out)
    folder = out / "project"
    src_dir = folder / "src"
    src_dir.mkdir(parents=True)
    (src_dir / "app.rs").write_text(app_rs, encoding="utf-8")

    name = f"jade-draft-probe-{backend}"
    host = aace_link.UI.parent / "auto-lang/crates/auto-host-runtime"
    native_std = aace_link.UI.parent / "auto-lang/crates/auto-native-std"
    manifest = aace_link.manifest(name, retained_grid=True, autodown=True) + f'''
[dependencies.auto-host-runtime]
path = {json.dumps(host.as_posix())}

[dependencies.auto-native-std]
path = {json.dumps(native_std.as_posix())}

[dependencies.tempfile]
version = "3"
'''
    steps = [
        'fn main() {',
        '    if cfg!(target_os = "linux") { println!("cargo:rustc-link-arg=-Wl,-z,stack-size=67108864"); }',
    ]
    if obj is not None:
        stem = obj.stem.removeprefix("lib")
        steps.extend([
            f'    println!("cargo:rustc-link-search=native={obj.parent.as_posix()}");',
            f'    println!("cargo:rustc-link-lib=static={stem}");',
        ])
    (folder / "build.rs").write_text("\n".join(steps + ["}", ""]), encoding="utf-8")
    (folder / "Cargo.toml").write_text(manifest, encoding="utf-8")
    shutil.copyfile(aace_link.UI / "Cargo.lock", folder / "Cargo.lock")
    shutil.copyfile(aace_link.TEMPLATES / "palette.rs", src_dir / "palette.rs")

    base_main = (UI_SCRIPTS / "aace_app_window.rs").read_text(encoding="utf-8")
    checks = (UI_SCRIPTS / "aace_window_checks.rs").read_text(encoding="utf-8")
    # Hook --jade-draft-probe right before run_desktop
    patched_main = base_main.replace(
        '    let check = arg.as_deref() == Some(std::ffi::OsStr::new("--self-check"));',
        '    if std::env::var_os("JADE_DRAFT_PROBE").is_some() {\n'
        '        install_host()?;\n'
        '        app::run_probe();\n'
        '        return Ok(());\n'
        '    }\n'
        '    let check = arg.as_deref() == Some(std::ffi::OsStr::new("--self-check"));',
    )
    sidecars = ""
    for sc_name, sc_info in sorted(pkg.get("rust_sidecars", {}).items()):
        shutil.copyfile(Path(sc_info["path"]), src_dir / f"{sc_name}.rs")
        sidecars += f"\nmod {sc_name};\n"
    (src_dir / "main.rs").write_text(patched_main + "\n" + checks + sidecars, encoding="utf-8")
    aace_link._palettes(folder, Path(pkg["themes"]["path"]), target, True)
    exe = aace_link._build(folder, name, target, True, folder, "build-")

    with tempfile.TemporaryDirectory(prefix=f"jade_recovery_{backend}_") as td:
        env = dict(os.environ, JADE_DRAFT_PROBE="1")
        for k in ("JADE_RECOVERY_PROBE_STAGE", "AUTO_JADE_WORKSPACE", "AUTO_PROJECT_DIR", "AUTO_OPEN_PATH"):
            env.pop(k, None)
        res = subprocess.run([str(exe)], cwd=td, env=env, capture_output=True, text=True, timeout=60)
        print(f"=== auto-jade draft recovery [{backend.upper()}] rc={res.returncode} ===")
        if res.stdout:
            print(res.stdout.strip())
        if res.stderr:
            print("STDERR:", res.stderr.strip())
        if res.returncode != 0:
            raise SystemExit(res.returncode)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--jade", type=Path, default=Path("/home/zpm/autostack/auto-jade"))
    ap.add_argument("--builds", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/aace-spark/builds/prod-jade"))
    ap.add_argument("--target", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/aace-spark/target-desktop"))
    ap.add_argument("--vm-src", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/aace-spark/aav-ui/workspace/aav_ui_recovered/src"))
    ap.add_argument("--out", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/aace-spark/runs/jade-draft-recovery"))
    ap.add_argument("--backends", nargs="+", default=["aav", "aac", "aa2r"], choices=["aav", "aac", "aa2r"])
    a = ap.parse_args()
    for b in a.backends:
        build_and_run(a.jade, a.builds / b, b, a.target, a.vm_src, a.out / b)


if __name__ == "__main__":
    main()
