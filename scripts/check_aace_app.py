"""Verify one isolated self-check or compare complete per-scenario evidence."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import time

from aace_isolated import isolated
from test_aace_app_window import SCENARIOS, check, write_json

EXE_SUFFIX = ".exe" if os.name == "nt" else ""
LIB_NAME = "app.lib" if os.name == "nt" else "libapp.a"


def read(path):
    return json.loads(path.read_bytes())


def hashes(path):
    return sha256(path.read_bytes()).hexdigest()


def trace(path, pid):
    history = []
    for row in path.read_text(encoding="utf8").splitlines():
        event = json.loads(row)
        check(event.pop("pid") == pid, f"wrong PID in {path}")
        check(len(event["state"]) == 53, "incomplete model")
        history.append(event)
    check(history and history[0]["event"] == "Init", f"missing initial state {path}")
    return history


def smoke(root, out):
    start = time.perf_counter()
    out.mkdir(parents=True)
    log = out / "events.jsonl"
    app = root / f"bin/auto-calc{EXE_SUFFIX}"
    with isolated([app, "--self-check"], out, {"AUTOUI_AACE_TRACE": str(log)}) as proc:
        check(proc.wait(timeout=7) == 0, f"self-check failed {root}")
        events = trace(log, proc.pid)
        check([e["state"]["display"] for e in events if e["event"] in ("Equals", "PasteEval")]
              == ["5", "0.3", "9"], "calculator self-check mismatch")
        check(events[-2]["state"]["pacc_lo"] == 15 and events[-1]["event"] == "Init",
              "programmer or reopen mismatch")
    elapsed = time.perf_counter() - start
    write_json(out / "self.json", dict(seconds=elapsed, events=len(events)))
    print(root.name, len(events), elapsed)


def verify_artifacts(root, exe):
    build = read(root / "build.json")
    digest = hashes(exe)
    win = read(root / "window-build.json")
    check(win["release"] and win["executable_sha256"] == digest == build["sha256"], "EXE drift")
    code = read(root / "code/units.json")
    backend = build["backend"]
    check(backend == code["backend"], "target mismatch")
    body = (root / "code/runtime.rs").read_bytes()
    check(sha256(body).hexdigest() == code["rust"] == win["runtime_sha256"], "runtime drift")
    check((b"mod vm {" in body) == (backend == "aav"), "unexpected VM linkage")
    if backend == "aac":
        check(win["object_sha256"] == hashes(root / "code" / LIB_NAME), f"missing native library {LIB_NAME}")
    for unit in code["units"]:
        folder = root / "code" / ("u%d" % unit["index"])
        check(unit["source_sha256"] == hashes(folder / "main.at"), "modified unit")
        if backend == "aav":
            check(hashes(folder / "main.abc") == unit["object_sha256"], "bad ABC")
        else:
            receipt = read(folder / "build/codegen.json")
            check(receipt["source_sha256"] == unit["source_sha256"], "bad native input")
            check(hashes(folder / "mod.rs") == unit["rust_sha256"], "modified binding")
    return build, win, code, digest


def collect(root, cases):
    build, win, code, digest = verify_artifacts(root, root / f"bin/auto-calc{EXE_SUFFIX}")
    iso = read(cases / "self/isolation.json")
    check(iso["sha256"] == digest and iso["processes"] == 1, "isolation failure")
    asts = read(root / "ast/index.json")
    same = dict(package=build["package"], sdk=code["sdk"], functions=code["functions"],
                form=win["component_sha256"], palettes=win["palettes_sha256"], icon=win["icon_sha256"],
                units=[u["source_sha256"] for u in code["units"]],
                ast={k: v["ast"] for k, v in asts["modules"].items()},
                self=trace(cases / "self/events.jsonl", iso["pid"]))
    results = {}
    screenshots = {}
    for name in SCENARIOS:
        run, = read(cases / name / "report.json")["runs"]
        check(run["passed"] and run["scenario"] == name, f"failed {name}")
        check(read(cases / name / "report.json")["sha256"] == digest, "tested another EXE")
        folder = cases / name / name
        events = trace(folder / "events.jsonl", run["pid"])
        check(len(events) == len(run["steps"]), f"event count mismatch in {name}")
        images = sorted((folder / "tests/screenshots").glob("*.png"))
        check(images, f"no snapshot for {name}")
        snapshots = {}
        for png in images:
            key = f"{name}/{png.stem}"
            snapshots[key] = hashes(folder / (png.stem + ".txt"))
            screenshots[key] = hashes(png)
        profile = folder / "profile.json"
        same[name] = dict(events=events, views=snapshots,
                          storage=read(profile) if profile.exists() else None)
        results[name] = dict(events=len(events), milliseconds=run["elapsed_ms"])
    return same, dict(build=build, tests=results, screenshots=screenshots)


def compare(roots, evidence, out):
    reference = None
    report = {}
    for root in roots:
        shared, detail = collect(root, evidence / root.name)
        if reference is None:
            reference = shared
        for key, value in shared.items():
            check(reference[key] == value, f"{root.name} diverged at {key}")
        backend = detail["build"]["backend"]
        report[backend] = detail
    check(set(report) == {"aav", "aac", "aa2r"}, "expected three targets")
    check(len({r["build"]["sha256"] for r in report.values()}) == 3, "duplicate EXE")
    shots = report["aav"]["screenshots"]
    diffs = [k for k in shots if any(r["screenshots"].get(k) != shots[k] for r in report.values())]
    summary = dict(verified=True, modules=len(reference["ast"]), units=len(reference["units"]),
                   functions=len(reference["functions"]), self_events=len(reference["self"]),
                   scenarios=len(SCENARIOS), snapshots=len(shots), png_differences=diffs,
                   events=sum(len(reference[k]["events"]) for k in SCENARIOS))
    print(json.dumps(summary))
    write_json(out, dict(summary=summary, targets=report))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path, nargs="+")
    parser.add_argument("--evidence", required=True, type=Path)
    parser.add_argument("--out", type=Path, help="compare 3 completed builds and save a report")
    opts = parser.parse_args()
    builds = [d.resolve() for d in opts.build]
    if opts.out and len(builds) == 3:
        compare(builds, opts.evidence.resolve(), opts.out)
    elif len(builds) == 1 and not opts.out:
        smoke(builds[0], opts.evidence.resolve() / builds[0].name / "self")
    else:
        parser.error("provide one build for isolation or three and --out for comparison")
