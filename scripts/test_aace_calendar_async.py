"""Verify auto-calendar read-only async HTTP suspension across AAV, AAC Release, and AA2R Release,
including real Iced event-loop subscription delivery (--iced-probe) under live X11."""
import argparse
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
from aace_store_compile import bindings, compile_store, emit_store
from aace_app_ir import partition
from aace_app_codegen import vm_source

ASYNC_READS = {
    "RunSearch": "events_search",
    "ExportIcs": "export_ics",
}

PROBE_MAIN = r'''
pub fn run_async_probe() {
    use std::time::{Duration, Instant};

    fn pump(app: &mut App) {
        let deadline = Instant::now() + Duration::from_secs(6);
        while let Some(msg) = app.tick_msg() {
            assert!(Instant::now() < deadline, "UI driver did not settle");
            assert_eq!(app.tick_interval_ms(), Some(8));
            app.on(msg);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(app.tick_interval_ms().is_none());
    }

    if std::env::args().any(|v| v == "--iced-probe") {
        auto_ui_runtime::ui::iced::run_app::<Live>().unwrap();
        panic!("event loop closed before the async response");
    }

    let mut a = App::new();
    let mut b = App::new();
    assert!(a.tick_msg().is_none());
    let seen = a.revision;

    // 1. Non-blocking suspension + rollback on ExportIcs
    assert!(a.dispatch_named("ExportIcs", None));
    assert!(a.reads.busy(), "expected ExportIcs to suspend");
    assert_eq!(a.revision, seen, "revision must not advance while pending");
    assert!(
        a.model["calendar_store_ics_export_text"].as_str().unwrap_or("").is_empty(),
        "state must not mutate before worker completion"
    );
    // Rendering while pending must work cleanly.
    std::hint::black_box(a.view());

    // 2. Independent live root keeps its own clock and request lifetime.
    assert!(b.tick_msg().is_none());
    b.on(AppMsg::ExportIcs);
    assert!(b.reads.busy());

    // 3. FIFO queuing while a read is in flight.
    a.on(AppMsg::SetSearchQuery("异步 🗓".to_owned()));
    a.on(AppMsg::RunSearch);
    assert!(
        a.model["calendar_store_search_query"].as_str().unwrap_or("").is_empty(),
        "queued SetSearchQuery must not mutate state while ExportIcs is in flight"
    );

    // 4. Settle root b first; root a remains pending independently.
    pump(&mut b);
    let b_ics = b.model["calendar_store_ics_export_text"].as_str().unwrap_or("").to_owned();
    assert!(
        b_ics.contains("BEGIN:VCALENDAR"),
        "b ExportIcs failed: status={:?} err={:?}",
        b.model["calendar_store_ics_status_msg"],
        b.model["calendar_store_store_err"]
    );
    assert!(a.reads.busy(), "a must stay independent of b");

    // 5. Settle root a: ExportIcs, SetSearchQuery, RunSearch commit in FIFO order (+3 revisions).
    pump(&mut a);
    let a_ics = a.model["calendar_store_ics_export_text"].as_str().unwrap_or("");
    assert_eq!(a_ics, b_ics);
    assert_eq!(a.model["calendar_store_search_query"].as_str(), Some("异步 🗓"));
    assert_eq!(
        a.model["calendar_store_search_active"].as_bool(),
        Some(true),
        "RunSearch did not activate search: err={:?}",
        a.model["calendar_store_store_err"]
    );
    assert_eq!(a.revision, seen + 3);
    assert_eq!(b.model["calendar_store_search_active"].as_bool(), Some(false));

    // 6. Empty query RunSearch takes early return synchronously without spawning async work.
    b.on(AppMsg::RunSearch);
    assert!(b.tick_interval_ms().is_none(), "empty RunSearch must stay synchronous");
    assert!(!b.reads.busy());

    // 7. Drop root while pending discards its result safely without affecting sibling root.
    a.on(AppMsg::ExportIcs);
    assert!(a.reads.busy());
    drop(a);
    b.on(AppMsg::ExportIcs);
    assert!(b.reads.busy());
    pump(&mut b);
    assert!(
        b.model["calendar_store_ics_export_text"].as_str().unwrap_or("").contains("BEGIN:VCALENDAR")
    );
    println!("PASS pending, view, FIFO, independent roots, empty input, drop and reuse");
}

#[derive(Clone, Debug)]
struct Live(App);
impl Default for Live {
    fn default() -> Self {
        let mut app = App::new();
        app.on(AppMsg::ExportIcs);
        assert!(app.reads.busy());
        Self(app)
    }
}
impl Component for Live {
    type Msg = AppMsg;
    fn tick_interval_ms(&self) -> Option<u32> {
        self.0.tick_interval_ms()
    }
    fn tick_msg(&self) -> Option<AppMsg> {
        self.0.tick_msg()
    }
    fn view(&self) -> View<AppMsg> {
        self.0.view()
    }
    fn on(&mut self, msg: AppMsg) {
        self.0.on(msg);
        if !self.0.reads.busy() {
            assert!(
                self.0.model["calendar_store_ics_export_text"]
                    .as_str()
                    .unwrap_or("")
                    .contains("BEGIN:VCALENDAR")
            );
            assert!(self.0.tick_interval_ms().is_none());
            println!("PASS iced task delivered and polling stopped");
            std::process::exit(0);
        }
    }
}
'''


def build_and_run(cal_root: Path, build_dir: Path, backend: str, target: Path, vm_src: Path, out: Path, run_iced: bool, frontend: Path, sdk: Path):
    pkg = resolve_app(cal_root)
    p = Program(pkg)
    groups, _ = zip(*partition(p))

    code_dir = build_dir / "code"
    cached_code = out / backend / "code"
    need_file = "main.abc" if backend == "aav" else "mod.rs"
    if not (code_dir / f"u{len(groups) - 1}" / need_file).is_file():
        if (cached_code / f"u{len(groups) - 1}" / need_file).is_file():
            code_dir = cached_code
        else:
            compile_dir = out / backend / "compile"
            if compile_dir.exists():
                shutil.rmtree(compile_dir)
            compile_store(pkg, frontend, compile_dir, backend, sdk, vm_src, 4)
            if cached_code.exists():
                shutil.rmtree(cached_code)
            shutil.move(str(compile_dir / "code"), str(cached_code))
            code_dir = cached_code
    if backend == "aav":
        abcs = [code_dir / f"u{i}" / "main.abc" for i in range(len(groups))]
        runtime_rs = bindings(p, groups, "aav", async_reads=ASYNC_READS) + vm_source(vm_src, abcs)
        obj = None
    elif backend == "aac":
        units_rs = "".join(
            f"mod abc{i} {{\n" + (code_dir / f"u{i}" / "mod.rs").read_text(encoding="utf-8") + "\n}\n"
            for i in range(len(groups))
        )
        runtime_rs = bindings(p, groups, "aac", async_reads=ASYNC_READS) + "\n" + units_rs
        obj = code_dir / "libapp.a"
    elif backend == "aa2r":
        units_rs = "".join(
            f"mod abc{i} {{\n" + (code_dir / f"u{i}" / "mod.rs").read_text(encoding="utf-8") + "\n}\n"
            for i in range(len(groups))
        )
        runtime_rs = bindings(p, groups, "aa2r", async_reads=ASYNC_READS) + "\n" + units_rs
        obj = None
    else:
        raise ValueError(backend)

    src_text = Path(pkg["entry"]).read_text(encoding="utf-8")
    component, _ = emit_store(src_text, pkg, async_reads=ASYNC_READS)
    app_rs = (
        runtime_rs
        + "\n#[allow(unused_imports)]\nuse crate::{storage_get, storage_set, clipboard_get, clipboard_set};\n"
        + f'pub const PACKAGE_ID: &str = "auto-calendar";\n'
        + f'pub const TITLE: &str = "AutoCalendar";\n'
        + f'pub const VERSION: &str = "{pkg["version"]}";\n'
        + 'pub const WINDOW: &str = "";\n'
        + component
        + "\n"
        + PROBE_MAIN
    )

    folder = out / backend / "project"
    if folder.exists():
        shutil.rmtree(folder)
    (folder / "src").mkdir(parents=True)
    (folder / "src/app.rs").write_text(app_rs, encoding="utf-8")

    host = aace_link.UI.parent / "auto-lang/crates/auto-host-runtime"
    native_std = aace_link.UI.parent / "auto-lang/crates/auto-native-std"
    crate_name = f"calendar-async-probe-{backend}"
    manifest = aace_link.manifest(crate_name, retained_grid=True) + f'''
[dependencies.auto-host-runtime]
path = "{host.as_posix()}"

[dependencies.auto-native-std]
path = "{native_std.as_posix()}"

[dependencies.tempfile]
version = "3"
'''
    steps = [
        'fn main() {',
        '    if cfg!(target_os = "linux") {',
        '        println!("cargo:rustc-link-arg=-Wl,-z,stack-size=67108864");',
        '    }',
    ]
    if obj is not None:
        path = obj.resolve(strict=True)
        stem = path.stem.removeprefix("lib")
        steps.extend([
            f'    println!("cargo:rustc-link-search=native={path.parent.as_posix()}");',
            f'    println!("cargo:rustc-link-lib=static={stem}");',
        ])
    (folder / "build.rs").write_text("\n".join(steps + ["}", ""]), encoding="utf-8")
    (folder / "Cargo.toml").write_text(manifest, encoding="utf-8")
    shutil.copyfile(aace_link.UI / "Cargo.lock", folder / "Cargo.lock")
    shutil.copyfile(aace_link.TEMPLATES / "palette.rs", folder / "src/palette.rs")

    main_rs = '''#![allow(dead_code, unused_imports)]
mod app;
mod palette;
use std::sync::{Mutex, OnceLock};
use std::collections::HashMap;
use auto_ui_runtime::ui::View;

fn mem_store() -> &'static Mutex<HashMap<String, String>> {
    static S: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}
pub fn storage_get(k: &str) -> String {
    mem_store().lock().unwrap().get(k).cloned().unwrap_or_default()
}
pub fn storage_set(k: &str, v: &str) {
    mem_store().lock().unwrap().insert(k.to_owned(), v.to_owned());
}
pub fn clipboard_get() -> String { String::new() }
pub fn clipboard_set(_v: &str) {}
pub fn tracing() -> bool { false }
pub fn record_event<M, A>(_e: &M, _a: &A) {}
pub fn calculation_limit<A>(_a: &A) { panic!("unexpected calculation_limit"); }
pub fn display_text<M: Clone + std::fmt::Debug>(text: String, style: &str) -> View<M> { View::text_styled(text, style) }

fn main() {
    app::run_async_probe();
}
'''
    (folder / "src/main.rs").write_text(main_rs, encoding="utf-8")
    aace_link._palettes(folder, Path(pkg["themes"]["path"]), target, True)
    exe = aace_link._build(folder, crate_name, target, True, folder, "build-")

    with tempfile.TemporaryDirectory(prefix=f"cal-async-{backend}-") as td:
        env = dict(os.environ)
        env["AUTO_CALENDAR_DATA_DIR"] = str(Path(td) / "data")
        env["AACE_ASYNC_TEST_DELAY_MS"] = "30"
        proc = subprocess.run([str(exe)], cwd=td, env=env, capture_output=True, text=True, timeout=60)
        print(f"=== auto-calendar async [{backend.upper()}] rc={proc.returncode} ===", flush=True)
        if proc.stdout:
            print(proc.stdout.strip(), flush=True)
        if proc.stderr:
            print("STDERR:", proc.stderr.strip(), flush=True)
        if proc.returncode != 0:
            raise SystemExit(proc.returncode)

        if run_iced:
            env_iced = dict(env)
            env_iced.setdefault("DISPLAY", ":1")
            env_iced.setdefault("VK_ICD_FILENAMES", "/usr/share/vulkan/icd.d/lvp_icd.json")
            env_iced["AUTO_CALENDAR_DATA_DIR"] = str(Path(td) / "data-iced")
            proc_iced = subprocess.run(
                [str(exe), "--iced-probe"], cwd=td, env=env_iced, capture_output=True, text=True, timeout=30
            )
            print(f"=== auto-calendar iced-probe [{backend.upper()}] rc={proc_iced.returncode} ===", flush=True)
            if proc_iced.stdout:
                print(proc_iced.stdout.strip(), flush=True)
            if proc_iced.stderr:
                print("STDERR:", proc_iced.stderr.strip(), flush=True)
            if proc_iced.returncode != 0:
                raise SystemExit(proc_iced.returncode)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cal-root", type=Path, default=Path("/home/zpm/autostack/auto-calendar"))
    ap.add_argument("--builds", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/aace-spark/builds/prod-calendar"))
    ap.add_argument("--target", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/aace-spark/target-desktop"))
    ap.add_argument("--vm-src", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/aace-spark/aav-ui/workspace/aav_ui_recovered/src"))
    ap.add_argument("--frontend", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/aace-spark/ui-frontend/bin/ui-frontend"))
    ap.add_argument("--sdk", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/plan-1526/sdk-v1"))
    ap.add_argument("--out", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/aace-spark/runs/calendar-async"))
    ap.add_argument("--backends", nargs="+", default=["aav", "aac", "aa2r"])
    ap.add_argument("--no-iced", action="store_true")
    args = ap.parse_args()
    for b in args.backends:
        build_and_run(args.cal_root, args.builds / b, b, args.target, args.vm_src, args.out, not args.no_iced, args.frontend, args.sdk)


if __name__ == "__main__":
    main()
