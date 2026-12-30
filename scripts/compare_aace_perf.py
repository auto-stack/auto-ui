"""Compare two measured Calc revisions, checking the application independently of code layout."""
import json
from pathlib import Path
import sys

from check_aace_app import collect, SCENARIOS
from check_aace_perf import builds, windows, runtime, read, same, sha, stats, timings, TARGETS


def verify_app(original, current):
    counts = {}
    for tag in TARGETS:
        a, old = collect(original / tag, original / "check" / tag)
        b, new = collect(current / "build/r1" / tag, current / "check" / tag)
        # Form code and generated unit boundaries change intentionally.
        for key in ("form", "units"):
            a.pop(key)
            b.pop(key)
        same([a,b], "original input, AST, declarations, state, events, persistence and view snapshots")
        same([old["screenshots"],new["screenshots"]], tag + " baseline PNGs")
        counts[tag] = {}
        for case in SCENARIOS:
            log = current / "check" / tag / case / case / "grid.jsonl"
            measurements = [json.loads(line) for line in log.read_bytes().splitlines()]
            assert [x["event"] for x in measurements] == [e["event"] for e in b[case]["events"]]
            last = measurements[-1]["counts"]
            assert len(last) == 5
            counts[tag][case] = last
        assert counts[tag]["basic"][1] and counts[tag]["basic"][2]
    return counts


def reconciliation(root):
    data = {}
    for tag in TARGETS:
        probe = read(root/"probes/time"/tag/"probe.json")
        assert probe["grid"] == sha(Path(__file__).with_name("aace_perf_grid.rs"))
        data[tag] = {}
        for mode in ("0","1"):
            samples = [read(root/f"grid/r{i}"/tag/mode/"result.json") for i in range(1,4)]
            for sample in samples:
                assert sample["binding"] == probe and sample["elapsed"] < 10
                assert sample["reuse"] == (mode == "1") and len(sample["ns"]) == 50
                if mode == "1":
                    assert sample["counts"][:2] == [1,50]
                else:
                    assert sample["counts"][:2] == [0,0]
            data[tag][mode] = {
                "first":stats([s["first"] for s in samples]),
                "update":stats([n for s in samples for n in s["ns"]]),
                "wall_s":[s["elapsed"] for s in samples],
            }
    return data


def compare(previous, root, original):
    old = read(previous/"summary.json")
    replay = root/"before"
    before = dict(builds=builds(previous, 3), windows=windows(replay, 6, source=previous),
                  runtime=runtime(replay, 3, ablations=False, source=previous))
    after = read(root/"summary.json")
    assert before["builds"]["package"] == after["builds"]["package"] == old["builds"]["package"]
    assert read(previous/"build/machine.json") == read(root/"build/machine.json")
    assert before["windows"]["pixels"] == after["windows"]["pixels"] == old["windows"]["pixels"]
    for case, item in after["runtime"].items():
        for key in ("expected","n"):
            same([item[key], before["runtime"][case][key], old["runtime"][case][key]], case + key)
    for tag in TARGETS:
        for stage in ("ast/index.json","code/units.json"):
            a,b = (read(d/"build/r1"/tag/stage) for d in (previous, root))
            if stage.startswith("ast"):
                assert a["frontend"] == b["frontend"]
                for module, x in a["modules"].items():
                    for key in ("source","ast"):
                        assert x[key] == b["modules"][module][key]
            else:
                for key in ("functions","fields","sdk"):
                    assert a[key] == b[key]
    detail = dict(grid=reconciliation(root), windows=verify_app(original,root))
    timings(replay)
    (replay/"summary.json").write_text(json.dumps(before,indent=2,ensure_ascii=False),encoding="utf8")
    (root/"controls.json").write_text(json.dumps(detail,indent=2,ensure_ascii=False),encoding="utf8")


if __name__ == '__main__':
    if not __debug__:
        raise SystemExit("run with assertions enabled")
    compare(*(Path(s).resolve(strict=True) for s in sys.argv[1:4]))
