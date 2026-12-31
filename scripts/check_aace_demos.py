"""Run one Windows demo in isolation or compare an entire release matrix.

Build each demo with aace_app.py in BUILDS/<number>/<backend>. Run with
--demo 003 --backend aac for one case. Use --out report.json after the cases
have completed. Each process gets its own storage and a fresh output directory.
"""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
from uuid import UUID

EXE_SUFFIX = ".exe" if os.name == "nt" else ""

from aace_app_package import resolve_app
from aace_app_window import package_id
from aace_isolated import isolated
from check_aace_app import hashes, read, verify_artifacts
from test_aace_app_window import check, write_json
from test_aace_demo_window import DEMOS as BASIC
from test_aace_series_window import DEMOS as SERIES, RESTART
from test_aace_pages_window import DEMOS as PAGES, RESTORE

DEMOS = {**BASIC, **SERIES, **PAGES}


BACKENDS = ("aav", "aac", "aa2r")
HERE = Path(__file__).resolve().parent


def package_for(number):
    direct = HERE.parent / "examples/ui" / number
    if direct.is_dir():
        return resolve_app(direct)
    directory, = (HERE.parent / "examples/ui").glob(number + "-*")
    return resolve_app(directory)


def run(root, out, number):
    exe = root / "bin" / (package_id(package_for(number)) + EXE_SUFFIX)
    folder = out / "self"
    folder.mkdir(parents=True)
    with isolated([exe, "--self-check"], folder, {"AUTOUI_AACE_TRACE": str(folder / "events.jsonl")}) as proc:
        check(proc.wait(timeout=6) == 0, f"isolated self-check failed for {exe}")
    script = "test_aace_series_window.py" if number in SERIES else "test_aace_demo_window.py"
    if number in PAGES:
        script = "test_aace_pages_window.py"
    subprocess.run([sys.executable, "-B", HERE / script,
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
    exe = root / "bin" / (package_id(package) + EXE_SUFFIX)
    build, window, code, digest = verify_artifacts(root, exe)
    check(root.name == build["backend"], "wrong backend")
    check(package["package_sha256"] == build["package"] == window["package_sha256"],
          "demo has changed since build")
    ast = read(root / "ast/index.json")
    for name, identity in ast["modules"].items():
        check(hashes(root / "ast" / (name + ".out")) == identity["ast"], "changed AST")
        check(package["modules"][name]["sha256"] == identity["source"], "wrong source")
    view = read(root / "view.json")
    public = set(code["fields"])
    if package.get("store"):
        public = {k for k in public if not k.startswith("back_db_")}
    check(public == view["fields"].keys(), "ABI field mismatch")
    desk = out / "window"
    report = read(desk / "report.json")
    iso = read(out / "self/isolation.json")
    check(iso["sha256"] == report["sha256"] == digest, "wrong executable")
    check(iso["processes"] == 1 and iso["exit"] == 0, "isolation failure")
    check(report["demo"] == number and report["scenario"] == DEMOS[number].__name__
          and report["passed"] and report["exit_code"] == 0 and report["elapsed_ms"] < 10000,
          "window failed")
    history = events(desk, report["pid"], view)
    tick = {"012": "Tick", "015": "tag_input_Tick", "016": "date_picker_Tick",
            "017": "ClockTick", "020": ("transport_controls_Tick", "media_player_Report"),
            "024": "Tick"}.get(number)
    ticks = (tick,) if isinstance(tick, str) else (tick or ())
    actions = [row for row in history if row["event"] not in ticks]
    steps = [row for row in report["steps"] if row["event"] not in ticks]
    check([(r["event"], r["arg"]) for r in actions] ==
          [(r["event"], r["arg"]) for r in steps], "wrong event order or payload")
    initial = events(out / "self", iso["pid"], view)
    if number in ("015", "016"):
        # Instance tokens are unique across the isolated runs.
        token = "tag_input_instance_token" if number == "015" else "date_picker_instance_token"
        first, second = initial[0]["state"][token], history[0]["state"][token]
        check(UUID(first) != UUID(second), "reused widget token")
        initial[0]["state"][token] = second
    if number != "020":
        check(initial == history[:1], "inconsistent initialization")
    images = {p.stem: hashes(p) for p in (desk / "tests/screenshots").glob("*.png")}
    check(images, "no rendered screenshot")
    # A virtual button may answer a synthetic press while its parent has
    # collapsed to zero height. Require the native scroll panes as well.
    panes = {"017": ("reply", 3), "018": ("first", 2), "019": ("home", 2)}
    if number in panes:
        screen, count = panes[number]
        tree = (desk / (screen + ".txt")).read_text(encoding="utf8")
        check(screen in images and tree.count("scrollable #vnode_") >= count,
              f"{number} missing scroll panes on {screen}")
    same = dict(package=build["package"], view=view, sdk=code["sdk"], fields=code["fields"],
                functions=code["functions"], component=window["component_sha256"],
                palettes=window["palettes_sha256"], frontend=ast["frontend"],
                ast={k: v["ast"] for k, v in ast["modules"].items()},
                units=[u["source_sha256"] for u in code["units"]], events=history,
                snapshots={k: hashes(desk / (k + ".txt")) for k in images})
    if number == "013":
        # Env.track() chooses direct calls on VM and request/completion on
        # desktop. Check both protocols before comparing the shared state.
        private = {"todo_store_todo_" + suffix for suffix in
                   ("request", "operation", "text", "id", "done")}
        pending = []
        for row in history:
            state = row["state"]
            pending.append({k: state.pop(k) for k in private})
            check(not state["todo_store_todo_pending"] and state["todo_store_todo_error"] == 0,
                  "unresolved Todo request")
        if root.name == "aav":
            check(all(not any(rec.values()) for rec in pending), "VM used desktop service")
        else:
            expected = {1: "list_todos", 2: "create_todo", 3: "update_todo", 4: "update_todo"}
            check([row["todo_store_todo_request"] for row in pending] ==
                  [1, 1, 2, 3, 3, 3, 3, 3, 3, 4], "unexpected Todo requests")
            check(all(expected[row["todo_store_todo_request"]] == row["todo_store_todo_operation"]
                      for row in pending), "wrong Todo service operation")
    if tick:
        # Timer counts, system time and tag session identifiers can differ.
        # Compare user actions and asserted field values across the three runs.
        same["events"] = [{k: r[k] for k in ("event", "arg", "checked")} for r in steps]
        if number == "012":
            same["snapshots"] = dict.fromkeys(images)
        elif number == "016":
            same["calendar"] = [{k: v for k, v in row["state"].items()
                                 if k != "date_picker_instance_token"} for row in actions]
        elif number == "017":
            import re
            same["chat"] = [{k: v for k, v in row["state"].items()
                             if k != "clock_secs"} for row in actions]
            for name in images:
                text = (desk / (name + ".txt")).read_text(encoding="utf8")
                stable = re.sub(r"⏱ \d+s", "⏱ <time>", text)
                same["snapshots"][name] = sha256(stable.encode()).hexdigest()
        elif number == "020":
            import re
            def _norm_arg(ev, val):
                if ev.startswith("transport_controls_"):
                    if isinstance(val, list) and val and isinstance(val[0], str):
                        return ["<binding>", *val[1:]]
                    if isinstance(val, str):
                        return "<binding>"
                return val
            same["events"] = [dict(event=r["event"], arg=_norm_arg(r["event"], r["arg"]),
                                   checked=r["checked"]) for r in steps]
            ignore = {"transport_controls_actionBinding", "transport_controls_actionBindings",
                      "transport_controls_editSrc", "transport_controls_src", "transport_controls_boundSrc",
                      "transport_controls_currentTime", "transport_controls_duration",
                      "transport_controls_seekable", "transport_controls_playbackState",
                      "player_store_current_time", "player_store_current_time_str",
                      "player_store_duration", "player_store_duration_str",
                      "player_store_time_progress_label", "player_store_progress_pct",
                      "player_store_current_url", "player_store_playlist",
                      "media_player_src", "media_player_actualSource", "media_player_actualTime",
                      "media_player_actualDuration", "media_player_actualSeekable",
                      "media_player_actualId", "media_player_actualRevision",
                      "media_player_actualState"}
            same["music"] = [{k: v for k, v in row["state"].items() if k not in ignore}
                             for row in actions]
            for name in images:
                text = (desk / (name + ".txt")).read_text(encoding="utf8")
                stable = re.sub(r"[-0-9.eE+]+ / 4(?:\.0)? 秒", "<time> / 4.0 秒", text)
                stable = re.sub(r"00:0\d / 00:04", "<clock> / 00:04", stable)
                stable = re.sub(r"progress: 0\.\d+", "progress: <p>", stable)
                stable = re.sub(r'\[Video\] [^\n"]+', '[Video] <src>', stable)
                same["snapshots"][name] = sha256(stable.encode()).hexdigest()
        elif number == "024":
            ignore = {"tickN", "monthly", "line_chart_data", "bar_chart_data",
                      "area_chart_data", "donut_chart_data"}
            same["charts"] = [
                {k: v for k, v in row["state"].items() if k not in ignore and not k.startswith(("line_chart_", "bar_chart_", "area_chart_", "donut_chart_"))}
                if row["event"] == "Pause" else row["state"]
                for row in actions
            ]
        else:
            same["notes"] = [r["state"]["notes_store_notes"] for r in actions]
    if number in RESTART or number in RESTORE:
        again = report["reopened"]
        check(again["passed"] and again["exit_code"] == 0 and again["elapsed_ms"] < 10000
              and again["pid"] != report["pid"], "failed to reopen saved profile")
        restored = events(desk / "reopened", again["pid"], view)
        key = {"012": "alarm1", "013": "todo_store_todos", "015": "notes_store_notes",
               "017": "chat_store_messages", "018": "book_store_books", "019": "video_store_videos",
               "020": "player_store_status_text", "021": "blog_store_articles",
               "022": "board_store_cards", "023": "article_store_articles"}[number]
        same["restored"] = restored[0]["state"][key]
    if number == "015":
        frame = read(desk / "saved-client.json")
        check(frame["pid"] == report["pid"] and frame["list_pixels"] > 80
              and frame["body_pixels"] > 20, "missing Notes list or article text")
        same["client_frames"] = {"saved": hashes(desk / "saved-client.png")}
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
    if number == "013":
        detail["service"] = pending
    if number in RESTART or number in RESTORE:
        detail["reopen_ms"] = again["elapsed_ms"]
    if number == "019":
        from aace_video_probe import CLIP, verify_video
        info = verify_video(desk)
        check(read(desk / "playback.json") == info, "player trace changed")
        detail["playback"] = info
        same["fixture"] = info["fixture_sha256"]
        # Each isolated window has its own absolute media path. Require
        # exactly that source, then compare the complete tree by clip digest.
        watch = (desk / "watch.txt").read_text(encoding="utf8")
        source = f'[Video] {(desk / CLIP).resolve().as_posix()}'
        check("watch" in images and watch.count(source + '"') == 1, "wrong video source")
        stable = watch.replace(source + '"', '[Video] ' + same["fixture"] + '"')
        same["snapshots"]["watch"] = sha256(stable.encode()).hexdigest()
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
    if number == "013":
        check(results["aac"]["service"] == results["aa2r"]["service"], "native service mismatch")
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
