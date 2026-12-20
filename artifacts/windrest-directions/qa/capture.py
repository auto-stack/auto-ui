"""Build a four-way movement and tool gallery from unmodified game screenshots.

    python -B capture.py installed --exe
    python -B capture.py test --runtime <age-2d-window.exe>
    python -B capture.py positions --exe --locations

Screenshots come from the actual in-engine preview_trade action. Gameplay
progression and backwards compatibility are tested separately in progress.py.
"""
from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory
import hashlib
import json
import re
import shutil
import subprocess

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parents[2]
GAME = REPO.parent / "age-examples/games/windrest-haven"
RUNTIME = REPO / "crates/autographics-auto-driver/target/release/age-2d-window.exe"
PREVIOUS = ROOT.parent / "original/WindRestHaven.exe"
TIMES = [.05, .16, .26, .37, .5, .56, .64, .74, .9]
DIRECTIONS = ["north", "south", "west", "east"]
# Four banks. The ripples should fall towards water even when reviewing the
# same animation from opposite sides of the jetty.
BANKS = {
    "north": ([14.15, 17.64], [640, 382]),
    "south": ([13.82, 14.72], [640, 302]),
    "west":  ([9.27, 17.97], [593, 404]),
    "east":  ([22.27, 12.6], [785, 301]),
}

# Anchors in viewport pixels, 1280x720. Only the browser zooms the picture.
STAGES = {
    "lumber":  ("伐木", "松风林", "pine_woods", [14.25, 12.32], "autumn", [640, 301]),
    "fruit":   ("摘果", "松风林", "pine_woods", [20.3, 11.8], "spring", [659, 301]),
    "herbs":   ("采花草", "松风林", "pine_woods", [14.18, 15.7], "summer", [640, 301]),
    "shore":   ("赶海", "潮汐湾", "tide_shore", [20.4, 12.9], "summer", [666, 285]),
    "fishing": ("钓鱼", "潮汐湾", "tide_shore", [9.85, 18.2], "summer", [630, 418]),
    "mining":  ("挖矿", "灵石矿洞", "spirit_cave", [9.25, 6.65], "spring", [592, 301]),
    "combat":  ("战斗", "月华广场", "moon_festival", [14., 14.2], "autumn", [640, 301]),
    "cook":    ("烹饪", "温暖农舍", "cottage", [8., 8.55], "spring", [640, 439]),
}


def setup():
    return [dict(op="set_viewport", width=1280, height=720), dict(op="set_locale", locale="zh_CN"),
            dict(op="step", steps=2, dt=.05)]


def act(*names):
    return [dict(op="dispatch_ui_action", action=name) for name in names]


def capture(label):
    return dict(op="capture", label=label)


def enter(stage):
    _, _, zone, pos, season, _ = stage
    return [dict(op="set_season", season=season), dict(op="warp_zone", zone=zone, spawn=pos),
            dict(op="step", steps=2, dt=.05)]


def actions(keys, locations):
    script = setup()
    for key in keys:
        script += enter(STAGES[key])
        if locations:
            script.append(capture(key))
            continue
        for direction in DIRECTIONS:
            if key == "fishing":
                script.append(dict(op="warp_zone", zone="tide_shore", spawn=BANKS[direction][0]))
                script.append(dict(op="step", steps=2, dt=.05))
            for tier in range(1, 5):
                for i, t in enumerate(TIMES):
                    script += [dict(op="preview_trade", key=key, tier=tier, direction=direction, time=t),
                               capture(f"{key}_{direction}_{tier}_{i}")]
    return script


def prepare(work, exe, runtime):
    if exe:
        shutil.copy2(exe, work / "WindRestHaven.exe")
        return [work / "WindRestHaven.exe"]
    project = work / "game"
    if not project.is_dir():
        for name in ("assets", "scripts", "ui", "zones", "data"):
            shutil.copytree(GAME / name, project / name)
        shutil.copy2(GAME / "project.json", project)
    return [runtime.resolve(), "--project", project]


def run(command, work, out, key, script):
    out.mkdir(exist_ok=True)
    path, report, log = (out / (key + suffix) for suffix in (".json", "_report.json", ".log"))
    path.write_text(json.dumps(script, indent=1), encoding="utf8")
    report.unlink(missing_ok=True)
    with log.open("wb") as stream:
        p = subprocess.run([*command, "--script", path, "--out-dir", out, "--report", report],
                            cwd=work, timeout=720, stdout=stream, stderr=subprocess.STDOUT)
    if p.returncode or not report.exists():
        raise RuntimeError(f"{log}\n" + log.read_text(encoding="utf8", errors="replace")[-1350:])
    r = json.loads(report.read_bytes())
    assert r["script_error_count"] == 0, r["last_script_error"]
    assert r["pass_outs"] == 0
    return r


def verify(keys, report, out):
    assert report["active_locale"] == "zh_CN"
    assert report["gold"] == 250 and report["stamina"] == 100
    assert report["script_kv"]["trade.claimed"] == "0"
    names = {a["label"] for a in actions(keys, False) if a["op"] == "capture"}
    records = report["captures"]
    assert names == {row["label"] for row in records} and len(names) == len(records)
    hashes = {}
    for row in records:
        name = row["label"]
        data = (out / (name + ".png")).read_bytes()
        assert data[16:24] == bytes.fromhex("00000500000002d0"), name
        hashes[name] = hashlib.sha256(data).hexdigest()
        assert row["sha256"] == hashes[name], name
    for key in keys:
        sets = {}
        for d in DIRECTIONS:
            for tier in range(1, 5):
                frames = [hashes[f"{key}_{d}_{tier}_{i}"] for i in range(len(TIMES))]
                assert len({frames[0], frames[2], frames[5]}) == 3, (key, d, tier, "poses")
                assert len(set(frames)) >= 5, (key, d, tier, "motion")
                sets[d, tier] = tuple(frames)
        assert len(set(sets.values())) == 16, f"reused direction or tool for {key}"
    print(f"PASS {len(keys)*16} sequences, {len(names)} frames at 1280×720.", flush=True)


def metadata(out, keys, p):
    jobs = {}
    for key in keys:
        name, place, _, _, _, focus = STAGES[key]
        job = p["trades"]["jobs"][key]
        tools = [pair[0] for pair in job["tools"]]
        icons = []
        for icon in job["icons"]:
            src = GAME / p["extra_atlases"][icon["atlas"]]
            dest = out / src.name
            if not dest.exists() or hashlib.sha256(dest.read_bytes()).digest() != hashlib.sha256(src.read_bytes()).digest():
                shutil.copy2(src, dest)
            png = src.read_bytes()
            width, height = (int.from_bytes(png[i:i+4], "big") for i in (16,20))
            icons.append([src.name, width, height, *icon["rect"]])
        assert len(tools) == len(icons) == 4
        jobs[key] = dict(name=name, place=place, focus=focus, tools=tools, icons=icons)
        if key == "fishing":
            jobs[key]["centers"] = {d:pos[1] for d,pos in BANKS.items()}
    manifest = dict(times=TIMES, directions=DIRECTIONS, jobs=jobs)
    (out / "reel.js").write_text("window.REEL=" + json.dumps(manifest, ensure_ascii=False) + ";",
                                  encoding="utf8")
    print((ROOT / "index.html").as_uri() + "?set=" + out.name, flush=True)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("name", nargs="?", default="installed")
    parser.add_argument("--runtime", type=Path, default=RUNTIME)
    parser.add_argument("--exe", nargs="?", type=Path, const=GAME / "WindRestHaven.exe")
    parser.add_argument("--locations", action="store_true")
    parser.add_argument("--plan", action="store_true")
    parser.add_argument("--only", choices=STAGES)
    parser.add_argument("--recheck", action="store_true")
    args = parser.parse_args()
    assert re.fullmatch(r"[a-zA-Z0-9_-]+", args.name)
    out = ROOT / args.name
    keys = [args.only] if args.only else list(STAGES)
    script = actions(keys, args.locations)
    if args.plan:
        frames = [op["label"] for op in script if op["op"] == "capture"]
        assert len(set(frames)) == len(frames)
        print(len(script), "steps,", len(frames), "frames")
        return
    if args.recheck:
        report = json.loads((out / "render_report.json").read_bytes())
    else:
        with TemporaryDirectory(prefix="_isolated_", dir=ROOT) as temp:
            work = Path(temp)
            report = run(prepare(work, args.exe, args.runtime), work, out, "render", script)
    if not args.locations:
        verify(keys, report, out)
        metadata(out, keys, json.loads((GAME / "project.json").read_bytes()))
    else:
        print("Location frames in", out)


if __name__ == "__main__":
    main()
