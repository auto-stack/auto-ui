"""Cross-check input identity and summarize desktop performance observations."""
from pathlib import Path
import hashlib
import json
import math
import csv
import sys
from statistics import median
from aace_perf_case import CASES

TARGETS = ("AAV", "AAC", "AA2R")
COLUMNS = ("transfer", "handler", "view", "iced", "drop_iced", "cached")


def read(path):
    return json.loads(path.read_bytes())


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def stats(vals):
    vals = sorted(vals)
    return dict(n=len(vals), median=median(vals), low=vals[0], high=vals[-1],
                p90=vals[math.ceil(.90*len(vals))-1] if len(vals) >= 10 else None,
                p95=vals[math.ceil(.95*len(vals))-1] if len(vals) >= 20 else None)


def same(values, name):
    if not values or any(x != values[0] for x in values):
        raise ValueError(f"missing or unequal {name}")
    return values[0]


def builds(root, rounds):
    j = read(root / "build/builds.json")
    assert len(j) == rounds * len(TARGETS)
    sdk = read(root/"build/machine.json")["sdk"]
    ordered = []
    common = []
    for i in range(rounds):
        for label in TARGETS[i%3:] + TARGETS[:i%3]:
            path = root / f"build/r{i+1}" / label
            sample = j[len(ordered)]
            assert sample["row"] == i+1 and sample["backend"] == label.lower()
            src = read(path / "code/units.json")
            win = read(path / "window-build.json")
            assert sample["package"] == win["package_sha256"]
            assert (path/"bin/auto-calc.exe").stat().st_size == sample["bytes"]
            assert sha(path/"code/runtime.rs") == win["runtime_sha256"]
            assert win["release"] and len(src["functions"]) == 391
            assert sha(path / "bin/auto-calc.exe") == sample["sha256"] == win["executable_sha256"]
            assert sample["sources"] == [sha(path / f"code/u{k}/main.at") for k in range(len(src["units"]))]
            spans = [u["span"] for u in src["units"]]
            assert spans and spans[0][0] == 0 and spans[-1][1] == len(src["functions"])
            assert all(a < b for a,b in spans)
            assert all(a[1] == b[0] for a,b in zip(spans, spans[1:]))
            assert (b"mod vm {" in (path/"code/runtime.rs").read_bytes()) == (label=="AAV")
            if label == "AAC":
                assert sha(path/"code/app.lib") == win["object_sha256"]
            for k, unit in enumerate(src["units"]):
                folder = path/f"code/u{k}"
                assert unit["source_sha256"] == sample["sources"][k]
                if label == "AAV":
                    assert sha(folder/"main.abc") == unit["object_sha256"]
                else:
                    receipt = read(folder/"build/codegen.json")
                    assert receipt["source_sha256"] == unit["source_sha256"]
                    assert receipt["sdk_digest"] == sdk
                    assert sha(folder/"mod.rs") == unit["rust_sha256"]
            trees = read(path/"ast/index.json")["modules"]
            common.append([sample["package"], src["functions"], {k:v["ast"] for k,v in trees.items()}, sample["sources"], win["component_sha256"],
                           win["icon_sha256"], win["palettes_sha256"], src["sdk"]])
            ordered.append(sample)
    identity = same(common, "package, units, widget, icon, themes and SDK")
    out = {}
    for label in TARGETS:
        rows = [s for s in j if s["backend"]==label.lower()]
        out[label] = {f: stats([x[f] for x in rows]) for f in
                      ("frontend_seconds","compile_seconds","link_seconds","wall_s","bytes")}
        out[label]["other_builds"] = [x["concurrent"] for x in rows]
    out.update(package=identity[0],sdk=sdk,tool_manifest=identity[-1])
    return out


def windows(root, iterations, *, source=None):
    source = source or root
    pixels = []
    out = {}
    for key in TARGETS:
        group = [read(root / f"windows/r{i+1}" / key / "report.json") for i in range(iterations)]
        sha_expected = read(source/"build/r1"/key/"build.json")["sha256"]
        assert all(x["ok"] and x["exit_code"]==0 and x["elapsed_ms"]<=10000 and x["sha256"]==sha_expected for x in group)
        fields = {f:stats([x[f] for x in group])
                  for f in ("window_ms","first_frame_ms","elapsed_ms","median_capture_ms")}
        for field in ("first_memory", "idle","after","peak"):
            fields[field] = {k:stats([x[field][k] for x in group]) for k in group[0][field]}
        for x in group:
            assert "".join(a["key"] for a in x["keys"])=="314159"
            pixels.append([x["client_px"], [a["mask_sha256"] for a in x["keys"]]])
        fields["response_ms"] = stats([a["ms"] for x in group for a in x["keys"]])
        fields["growth_bytes"] = stats([x["after"]["private"]-x["idle"]["private"] for x in group])
        out[key] = fields
    out["pixels"] = same(pixels, "digit masks and client size")
    return out


def runtime(root, iterations, *, ablations=True, source=None):
    measured = source or root
    cases = {}
    exe_ids = {}
    for case in CASES:
        per_target = {}
        output = []
        counts = []
        n = []
        comparison = "digits" if case in CASES[:6] else "ram" if case in ("equal","mode") else None
        if not ablations:
            comparison = None
        for key in TARGETS:
            record = read(measured/"build/r1"/key/"window-build.json")
            result = {}
            for mode in ["count","time"]+([comparison] if comparison else []):
                q = measured/"probes"/mode/key
                manifest = read(q/"probe.json")
                assert manifest["mode"] == mode
                assert manifest["bench"] == sha(q/"project/src/perf.rs")
                assert manifest["bench"] == sha(Path(__file__).with_name("aace_perf.rs"))
                assert record["runtime_sha256"] == manifest["runtime"]
                assert manifest["original"] == record["executable_sha256"]
                if (mode,key) not in exe_ids:
                    exe_ids[mode,key] = sha(q/"probe.exe")
                assert exe_ids[mode,key] == manifest["probe"]
                sample_root = measured if mode == "count" else root
                folder = [sample_root / f"runs/r{i+1}"/mode/key/case for i in range(1 if mode=="count" else iterations)]
                if case in ("mode","equal"):
                    expected = {"calc_mode":"programmer"} if case=="mode" else {"calc_hist":"2+3||5"}
                    for d in folder:
                        profile = d/"profile.json"
                        if mode == "ram":
                            assert not profile.exists()
                        else:
                            assert read(profile) == expected
                meta = [read(d/"result.json") for d in folder]
                data = [read(d/"samples.json") for d in folder]
                runs = [sample["result"] for sample in data]
                assert all(sample["case"] == case and
                           sample["n"] == m["n"] == len(sample["result"]["ns"]) > 0
                           for m, sample in zip(meta, data))
                assert all(m["binding"]==manifest and m["case"]==case and m["wall"]<=10 for m in meta)
                for r in runs:
                    if "answer" in r:
                        output.append(r["answer"])
                    else:
                        output.append([r["check"]["model"],r["check"]["nodes"]])
                if mode=="count":
                    x = runs[0]
                    t = {"eval":x["host"]} if "host" in x else {k:x["check"][k] for k in ("on","view","cached")}
                    assert all(d["failed_invocations"]==0 for d in t.values())
                    result["accounting"] = t
                    assert meta[0]["n"] == 1
                    counts.append({k: {a:b for a,b in v.items() if a!="run_abc"} for k,v in t.items()})
                    continue
                n.extend([m["n"] for m in meta])
                tab = {}
                for idx, col in enumerate(("eval",) if "answer" in runs[0] else COLUMNS):
                    ns = [x[idx] if isinstance(x,list) else x for run in runs for x in run["ns"]]
                    tab[col] = stats(ns)
                    tab[col]["first"] = stats([r["first"][idx] if isinstance(r["first"],list) else r["first"] for r in runs])
                    tab[col]["per_run"] = [s["p50"][idx] for s in meta]
                if "answer" in runs[0]:
                    tab["per_s"] = stats([len(x["ns"])*1e9/x["batch_ns"] for x in runs])
                tab["peak_private"] = stats([s["after"][3] for s in runs])
                tab["private_delta"] = stats([s["after"][1]-s["before"][1] for s in runs])
                result[mode] = tab
            per_target[key] = result
        same(counts, case+" host counts")
        cases[case] = dict(n=same(n, case+" batch sizes"), expected=same(output,case+" results"),
                           targets=per_target)
    return cases


def timings(root):
    rows = []

    def add(path, mode, label, case, n, seconds):
        load = read(path.parent/"load.json")
        rows.append([mode, label, case, n, round(seconds,6), round(load[0],4),
                     load[1], load[3], int(bool(load[2] or load[4])), path.relative_to(root)])

    for path in sorted(root.glob("windows/r*/*/report.json")):
        if path.parent.name not in TARGETS:
            continue  # archived failed attempts are reported separately
        x = read(path)
        add(path, "window", path.parent.name, "314159", len(x["keys"]), x["elapsed_ms"]/1000)
    for path in sorted(root.glob("runs/r*/*/*/*/result.json")):
        x = read(path)
        add(path, x["binding"]["mode"], path.parents[1].name, x["case"], x["n"], x["wall"])
    with (root/"cases.csv").open("w", encoding="utf-8-sig", newline="") as f:
        w = csv.writer(f)
        w.writerow(["mode","backend","case","n","case_s","wait_s","cpu_start_pct","cpu_end_pct",
                    "builder_seen","record"])
        w.writerows(rows)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("do not disable assertions for verification")
    root = Path(sys.argv[1]).resolve()
    if sys.argv[2:] not in ([], ["--main-only"]):
        raise SystemExit("usage: check_aace_perf.py <root> [--main-only]")
    result = dict(builds=builds(root,3), windows=windows(root,6),
                  runtime=runtime(root,3, ablations=len(sys.argv)==2))
    timings(root)
    (root/"summary.json").write_text(json.dumps(result, ensure_ascii=False, indent=2),encoding="utf8")
