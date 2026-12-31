"""Prepare timing, counting and isolated A/B binaries from a measured Release."""
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import sys
import time
import re
from aace_link import _build

EXE_SUFFIX = ".exe" if os.name == "nt" else ""
LIB_NAME = "app.lib" if os.name == "nt" else "libapp.a"


def digest(p):
    return sha256(p.read_bytes()).hexdigest()


def replace_once(src, needle, code):
    if src.count(needle) != 1:
        raise ValueError("expected one " + needle[:50])
    return src.replace(needle, code)


def roundtrip(src):
    # Identical generated state marshaling, with only the message handler elided.
    body = src[src.index("impl App { fn handle("):]
    left = body[:body.index("match msg {")]
    right = body[body.index("if heap(|a| a.failed) { return false; }"):]
    right = right[:right.index("true }) } }")+len("true }) } }")]
    left = replace_once(left, "fn handle(&mut self, msg: AppMsg)", "pub fn perf_roundtrip(&mut self)")
    return left + "heap(|a| { std::hint::black_box(&mut a.model); });\n" + right


def variant(src, mode):
    if mode == "count":
        sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "auto-lang/scripts"))
        from aace_perf_host import instrument
        return instrument(src)
    if mode == "digits":
        # Experimental only. Reuse existing constant string handles for 1 ASCII
        # digit. All non-digit and non-ASCII cases use the existing implementation.
        if 'static STRINGS: &[&str] = &["0","1","2","3","4","5","6","7","8","9",' not in src:
            raise ValueError("unexpected constant pool")
        src = replace_once(src, "let piece = if s.is_ascii()", """if b == a + 1 && b <= s.len() && s.is_ascii() {
                    let ch = s.as_bytes()[a];
                    if ch.is_ascii_digit() { return -i32::from(ch - b'0'); }
                }
                let piece = if s.is_ascii()""")
    elif mode not in ("time", "ram"):
        raise ValueError(mode)
    return src + """
pub fn perf_reset() {}
pub fn perf_totals()->serde_json::Value { serde_json::Value::Null }
"""


def build(original, out, target, mode):
    start = time.perf_counter()
    record = json.loads((original / "window-build.json").read_bytes())
    runtime = original / "code/runtime.rs"
    project = original / "project"
    if not (record["release"] and digest(runtime) == record["runtime_sha256"]
            and digest(original / ("bin/auto-calc" + EXE_SUFFIX)) == record["executable_sha256"]
            and digest(project / "src/palettes.json") == record["palettes_sha256"]):
        raise ValueError("changed input project")
    if record["object_sha256"] and digest(original / "code" / LIB_NAME) != record["object_sha256"]:
        raise ValueError("changed AAC library")
    folder = out / "project"
    src = folder / "src"
    src.mkdir(parents=True)
    for file in ("Cargo.lock", "build.rs", "app.rc", "app.ico", "src/palette.rs", "src/palettes.json"):
        if (project / file).is_file():
            shutil.copyfile(project / file, folder / file)
    name = "calc-probe-" + sha256(str(folder).encode()).hexdigest()[:16]
    manifest = (project / "Cargo.toml").read_text(encoding="utf8")
    manifest, n = re.subn(r'name = "aace-app-[0-9a-f]+"', f'name = "{name}"', manifest)
    if n != 1:
        raise ValueError("expected one project name")
    measure_grid = mode == "time" and "retained-grid" in manifest
    if measure_grid:
        manifest += '\n[dependencies.iced_core]\nversion = "0.14"\n'
        shutil.copyfile(Path(__file__).with_name("aace_perf_grid.rs"), src/"perf_grid.rs")
    (folder / "Cargo.toml").write_bytes(manifest.encode())
    app = (project / "src/app.rs").read_bytes()
    raw = runtime.read_bytes()
    if not app.startswith(raw):
        raise ValueError("generated app differs from runtime")
    code = raw.decode("utf-8")
    text = variant(code, mode) + "\n" + roundtrip(code) + "\n"
    (src / "app.rs").write_bytes(text.encode() + app[len(raw):])
    shutil.copyfile(Path(__file__).with_name("aace_perf.rs"), src / "perf.rs")
    main = (project / "src/main.rs").read_text(encoding="utf8")
    if mode == 'ram' and "static PREFERENCES:" in main:
        raise ValueError("write-behind enabled: the synchronous r5 RAM ablation does not apply")
    if mode == 'ram':
        # Controlled ablation for write-through latency. Private empty storage
        # per process, no disk. All other event, UI and calculation code stays.
        main = replace_once(main, "storage::shim_storage_get(key.into())",
                            'ram_store().lock().unwrap().get(key).cloned().unwrap_or_default()')
        main = replace_once(main, "storage::shim_storage_set(key.into(), value.into());",
                            'ram_store().lock().unwrap().insert(key.into(),value.into());')
        main += """
fn ram_store()-> &'static Mutex<std::collections::HashMap<String,String>> {
    static RAM: OnceLock<Mutex<std::collections::HashMap<String,String>>> = OnceLock::new();
    RAM.get_or_init(||Mutex::new(Default::default()))
}
"""
    main = replace_once(main, "mod app;", "mod app;\nmod perf;")
    main = replace_once(main, "    install_host()?;", """
    install_host()?;
    if let Ok(case) = std::env::var("AACE_PERF_CASE") {
        let n:usize = std::env::var("AACE_PERF_N")?.parse()?;
        perf::run(&case,n,&std::env::var("AACE_PERF_OUT")?);
        return Ok(());
    }""")
    if measure_grid:
        main = replace_once(main, "mod perf;", "mod perf;\nmod perf_grid;")
        main = replace_once(main, '    if let Ok(case) = std::env::var("AACE_PERF_CASE")', """
    if let Ok(reuse) = std::env::var("AACE_PERF_GRID") {
        perf_grid::run(reuse == "1", &std::env::var("AACE_PERF_OUT")?);
        return Ok(());
    }
    if let Ok(case) = std::env::var("AACE_PERF_CASE")""")
    (src / "main.rs").write_bytes(main.encode())
    exe = _build(folder, name, target, True, out, "probe-")
    result = out / ("probe" + EXE_SUFFIX)
    shutil.copy2(exe, result)
    data = dict(mode=mode, original=record["executable_sha256"], runtime=digest(runtime),
                probe=digest(result), bench=digest(src / "perf.rs"), sec=time.perf_counter()-start)
    if measure_grid:
        data["grid"] = digest(src/"perf_grid.rs")
    (out / "probe.json").write_text(json.dumps(data, indent=2), encoding="utf8")
    print(out, data["sec"], flush=True)


if __name__ == "__main__":
    original, dest, target = (Path(p).resolve() for p in sys.argv[1:4])
    for mode in sys.argv[4:]:
        for key in ("aac", "aa2r", "aav"):
            src_dir = original / key if (original / key).is_dir() else original / key.upper()
            build(src_dir, dest / mode / key, target, mode)
