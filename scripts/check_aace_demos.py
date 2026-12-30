"""Run one Windows demo in isolation or compare an entire release matrix.

Build each demo with aace_app.py in BUILDS/<number>/<backend>. Run with
--demo 003 --backend aac for one case. Use --out report.json after the cases
have completed. Each process gets its own storage and a fresh output directory.
"""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from aace_app_package import resolve_app
from aace_app_window import package_id
from aace_isolated import isolated
from check_aace_app import hashes, read, verify_artifacts
from test_aace_app_window import check, write_json
from test_aace_demo_window import DEMOS


BACKENDS = ("aav", "aac", "aa2r")
HERE = Path(__file__).resolve().parent


def package_for(number):
    directory, = (HERE.parent / "examples/ui").glob(number + "-*")
    return resolve_app(directory)


def run(root, out, number):
    exe = root / "bin" / (package_id(package_for(number)) + ".exe")
    folder = out / "self"
    folder.mkdir(parents=True)
    with isolated([exe, "--self-check"], folder, {"AUTOUI_AACE_TRACE": str(folder / "events.jsonl")}) as proc:
        check(proc.wait(timeout=6) == 0, f"isolated self-check failed for {exe}")
    subprocess.run([sys.executable, "-B", HERE / "test_aace_demo_window.py",
                    "--exe", exe, "--out", out / "window", "--demo", number], check=True)


def events(directory, pid, view):
    rows = []
    sensitive = set(view["sensitive_fields"])
    for line in (directory / "events.jsonl").read_bytes().splitlines():
        row = json.loads(line)
        check(row.pop("pid") == pid, f"foreign event in {directory}")
        check(row["state"].keys() == view["fields"].keys(), "incomplete scalar state")
        for field in sensitive:
            check(row["state"][field] is None, "sensitive state in trace")
            if row["event"] == view["inline_inputs"].get(field):
                check(row["arg"] is None, "sensitive event in trace")
        rows.append(row)
    check(rows and rows[0]["event"] == "Init", "missing initial state")
    return rows


def collect(root, out, number, package):
    exe = root / "bin" / (package_id(package) + ".exe")
    build, window, code, digest = verify_artifacts(root, exe)
    check(root.name == build["backend"], "wrong backend")
    check(package["package_sha256"] == build["package"] == window["package_sha256"],
          "demo has changed since build")
    ast = read(root / "ast/index.json")
    for name, identity in ast["modules"].items():
        check(hashes(root / "ast" / (name + ".out")) == identity["ast"], "changed AST")
        check(package["modules"][name]["sha256"] == identity["source"], "wrong source")
    view = read(root / "view.json")
    check(code["fields"].keys() == view["fields"].keys(), "ABI field mismatch")
    desk = out / "window"
    report = read(desk / "report.json")
    iso = read(out / "self/isolation.json")
    check(iso["sha256"] == report["sha256"] == digest, "wrong executable")
    check(iso["processes"] == 1 and iso["exit"] == 0, "isolation failure")
    check(report["demo"] == number and report["scenario"] == DEMOS[number].__name__
          and report["passed"] and report["exit_code"] == 0 and report["elapsed_ms"] < 10000,
          "window failed")
    history = events(desk, report["pid"], view)
    check(len(history) == len(report["steps"]), "wrong event count")
    check(events(out / "self", iso["pid"], view) == history[:1], "inconsistent initialization")
    images = {p.stem: hashes(p) for p in (desk / "tests/screenshots").glob("*.png")}
    check(images, "no rendered screenshot")
    same = dict(package=build["package"], view=view, sdk=code["sdk"], fields=code["fields"],
                functions=code["functions"], component=window["component_sha256"],
                palettes=window["palettes_sha256"], frontend=ast["frontend"],
                ast={k: v["ast"] for k, v in ast["modules"].items()},
                units=[u["source_sha256"] for u in code["units"]], events=history,
                snapshots={k: hashes(desk / (k + ".txt")) for k in images})
    if number == "010":
        frames = {}
        for name in ("draft", "receipt"):
            frame = read(desk / "client" / (name + ".json"))
            check(frame["pid"] == report["pid"] and len(frame["line_pixels"]) == 2
                  and min(frame["line_pixels"]) > 30, "missing client text")
            frames[name] = hashes(desk / "client" / (name + ".png"))
        same["client_frames"] = frames
    detail = dict(build=build, screenshots=images, client_frames=same.get("client_frames", {}),
                  elapsed_ms=report["elapsed_ms"])
    return same, detail


def compare(builds, cases, number):
    package = package_for(number)
    results = {}
    reference = None
    for backend in BACKENDS:
        common, result = collect(builds / backend, cases / backend, number, package)
        if reference is None:
            reference = common
        for key, value in common.items():
            check(reference[key] == value, f"{number} {backend} mismatch in {key}")
        results[backend] = result
    check(len({x["build"]["sha256"] for x in results.values()}) == 3, "duplicate EXE")
    different = [name for name in reference["snapshots"]
                 if len({x["screenshots"][name] for x in results.values()}) > 1]
    return dict(name=package["name"], package=reference["package"], events=len(reference["events"]),
                captures=len(reference["snapshots"]), png_differences=different, targets=results)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--builds", type=Path, required=True)
    parser.add_argument("--cases", type=Path, required=True)
    parser.add_argument("--demo", choices=DEMOS)
    parser.add_argument("--backend", choices=BACKENDS)
    parser.add_argument("--out", type=Path)
    a = parser.parse_args()
    builds, cases = a.builds.resolve(), a.cases.resolve()
    if a.out and not a.backend:
        results = {}
        for number in [a.demo] if a.demo else DEMOS:
            result = compare(builds / number, cases / number, number)
            print(number, result["name"], result["events"], result["png_differences"])
            results[number] = result
        write_json(a.out, results)
    elif a.demo and a.backend and not a.out:
        run(builds / a.demo / a.backend, cases / a.demo / a.backend, a.demo)
    else:
        parser.error("use --demo and --backend for one test, --out for comparison")
