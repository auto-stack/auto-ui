"""Audit V3 actors, PCA controls, lighting probes and three paired high-detail studies."""
from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path
from statistics import fmean

import numpy as np

from bake import AGE, call, write_json
from mv_measure import digest, read_json, rgb
from nose_contours import describe
from nose_fit import CALIBRATE, VIEWS, observed
from nose_lights import DIRECTIONS, run as lighting
from nose_soft_fit import measure
from nose_soft_report import PHASES, check_errors, comparison, winner
from nose_v3_fit import Subject, provenance, score
from nose_v3_review import STUDIES, VARIANTS, bounds
from nose_views import CENTRES, VIEWS as SHOTS
from verify import require
from verify_nose import _glb, verify


def geometry(chart, rec, ablation, no_pca):
    """Rebuild the final GLB from the controls. Check the inherited animation streams."""
    root, key = chart.root, chart.key
    delta = chart.displacement(rec["parameters"])
    direct = np.linalg.norm(delta-chart.displacement(no_pca), axis=1)
    require(np.isclose(ablation["basis_peak_mm"], direct.max())
            and np.isclose(ablation["peak_mm"], np.linalg.norm(delta, axis=1).max())
            and np.isclose(ablation["basis_rms_mm"], np.mean(direct[chart.exterior > .15]**2)**.5),
            f"{key}: stale PCA displacement")
    require(sha256(chart.build(rec["parameters"])).hexdigest() == rec["glb_sha256"],
            f"{key}: frozen controls no longer reproduce the GLB")
    before = _glb(root/"before"/(key+".glb"))[0]
    after = _glb(root/"after"/(key+".glb"))[0]
    for stream in ("tri", "w", "d"):
        require(np.array_equal(before[stream], after[stream]), f"{key}: changed {stream}")
    for phase, shift in (("before", np.zeros_like(delta)), ("after", delta)):
        actual = chart.geometry(shift)
        require(actual == ablation[phase], f"{key}: stale {phase} geometry")
    return {phase: ablation[phase] for phase in PHASES}


def summaries(geo):
    rows = []
    for phase, label in zip(PHASES, ("V2", "V3")):
        values = geo[phase]
        rows.append(dict(label=label+" · 翼缘标记点对平均间距", unit="mm",
                         value=values["edge_mean_mm"]))
        rows.append(dict(label=label+" · 翼缘标记点对最小间距", unit="mm",
                         value=values["edge_min_mm"]))
    return rows


def inspect_actor(root, key, exe):
    params = root/"controls"/(key+".at")
    basis = root/"basis"/(key+".json")
    search = root/"trials"/key/"search.json"
    ablation = search.with_name("ablation.json")
    rec, pca, run, extra = map(read_json, (params, basis, search, ablation))
    model = Subject(root, key)
    for name, expected in provenance(model, exe).items():
        require(rec[name] == expected, f"{key}: changed {name}")
    require(rec["reference_sha256"] == digest(root.parent/"nose-v2"/"refs"/(key+".png")),
            f"{key}: changed reference")
    require(rec["glb_sha256"] == digest(root/"after"/(key+".glb")), f"{key}: changed V3 model")
    require(rec["scene_sha256"] == digest(root/"after"/(key+".age3d.at")), f"{key}: changed scene")
    require(len(set(pca["ids"])) == len(pca["ids"]) >= 4 and
            set(pca["ids"]) == set(pca["leave_one_out_mm"]) and
            0 < pca["kept"] == len(pca["variance_fractions"]) <= pca["rank"] and
            np.isclose(sum(pca["variance_fractions"]), pca["retained"]) and
            np.allclose(np.mean(list(pca["leave_one_out_mm"].values()), axis=0), pca["loo_mean_mm"]),
            f"{key}: inconsistent PCA metadata")
    best = winner(run, rec)
    require(run["winner"] == rec["trial"], f"{key}: winner mismatch")
    no_pca = {k: (0. if k == "mean" or k.startswith("pc") else x) for k, x in rec["parameters"].items()}
    geo = geometry(model, rec, extra, no_pca)
    for attempt in run["attempts"]:
        if "rejected" not in attempt:
            check_errors(attempt["errors"], key+"/"+attempt["trial"])
            require(attempt["score"] == score(attempt["errors"], attempt["geometry"], geo["before"]),
                    f"{key}: inconsistent ranking")
    require(best["geometry"]["projected"]["profile"] == geo["after"]["projected"]["profile"],
            f"{key}: stale side projection")
    goal, target = model.goal, model.target
    curves = dict(reference=target, before=model.baseline,
                  after={v: describe(rgb(root/"after"/key/(v+".png")), v) for v in CALIBRATE})
    readings, errors = dict(reference=goal), {}
    for phase in PHASES:
        readings[phase] = observed(root/phase, key, VIEWS)
        errors[phase] = measure(root/phase, key, goal, target)
    require(errors["before"] == run["before"], f"{key}: changed V2 measurements")
    require(errors["after"] == best["errors"], f"{key}: replay drift")
    for mode, recipe in (("without_pca", no_pca), ("skin_only", model.parameters())):
        errors[mode] = extra[mode]
        folder = search.parent/mode
        require(sha256(model.build(recipe)).hexdigest() == extra[mode+"_sha256"] ==
                digest(folder/(key+".glb")), f"{key}: unexpected {mode} model")
        require(measure(folder, key, goal, target) == errors[mode], f"{key}: stale {mode} result")
    for stage, values in errors.items():
        check_errors(values, key+"/"+stage)
    views = {v: comparison(v, readings, curves, errors) for v in VIEWS}
    for view, row in views.items():
        a, b = (geo[s]["projected"][view]["visible_mm2"] for s in PHASES)
        row["note"] += (f" 在 AGE 相机下，模型内壁标记的可见投影面积为 {a:.2f} → {b:.2f} mm²。"
                        "仅比较网格遮挡，未用 AI 图推算面积。")
    means = {stage: {metric: fmean(values[v][metric] for v in CALIBRATE) for metric in ("ratio", "curve")}
             for stage, values in errors.items()}
    print(key, rec["trial"], "replayed, averages", means, flush=True)
    return dict(views=views, readings=readings, curve_readings=curves, errors=errors,
                averages=means, geometry=geo, summary=summaries(geo),
                displacement_mm={k:extra[k] for k in ("peak_mm", "basis_rms_mm", "basis_peak_mm")},
                pca={k:pca[k] for k in ("ids","rank","kept","retained","loo_mean_mm")},
                control_sha256=digest(params), reference_sha256=rec["reference_sha256"],
                basis_sha256=rec["basis_sha256"], basis_metadata_sha256=digest(basis),
                search_sha256=digest(search), ablation_sha256=digest(ablation),
                trial=rec["trial"], score=best["score"], parameters=rec["parameters"], skin=rec["skin"])


def inspect_studies(root, exe):
    folder = root/"studies"
    results = read_json(folder/"measurements.json")
    require(set(results) == set(STUDIES), "Incomplete nose study")
    for key in STUDIES:
        item = results[key]
        plate = folder/(key+".png")
        h, w, _ = rgb(plate).shape
        require(set(item["views"]) == set(VIEWS), f"{key}: missing reference views")
        for view in VIEWS:
            bounds(item["views"][view], view, (w, h))
        if "reference_sha256" in item:
            require(item["reference_sha256"] == digest(plate), f"{key}: changed study reference")
        if "control_sha256" in item:
            require(item["control_sha256"] == digest(folder/(key+".at")), f"{key}: changed study control")
        for variant in VARIANTS:
            scene = folder/variant
            report = read_json(scene/key/"report.json")
            live = call(exe, scene, "validate", key+".age3d.at")
            require(live["passed"] and report["passed"] and report["stats"] == live["stats"],
                    f"{variant}/{key}: stale scene or model")
            for capture in (live, report):
                require(sorted(s["name"] for s in capture["shots"]) == sorted(VIEWS),
                        f"{variant}/{key}: wrong views")
            for shot in report["shots"]:
                name = shot["name"]
                require(shot["file"] == name+".png" and not shot["inspection"]["failures"],
                        f"{variant}/{key}/{name}: invalid render")
                image = rgb(scene/key/(name+".png"))
                require(list(image.shape[1::-1]) == report["size"], f"{variant}/{key}/{name}: wrong size")
    return results


def fingerprints(root):
    """Hash the entire published evidence set, independent of filenames supplied in JSON."""
    files = ["lighting.json", "studies/measurements.json", "stage.age3d.at"]
    for key in CENTRES:
        files += [f"controls/{key}.at", f"refs/{key}.png", f"basis/{key}.json", f"basis/{key}.npz",
                  f"trials/{key}/search.json", f"trials/{key}/ablation.json"]
        for mode in ("without_pca", "skin_only"):
            prefix = f"trials/{key}/{mode}/{key}"
            files += [prefix+ext for ext in (".age3d.at", ".glb", "/report.json")]
            files += [f"{prefix}/{v}.png" for v in CALIBRATE]
        for phase in PHASES:
            files += [f"{phase}/{key}/{v}.png" for v in SHOTS]
            files += [f"{phase}/{key}{ext}" for ext in (".age3d.at", ".glb", "/report.json")]
            prefix = f"lights/{phase}/{key}/"
            files += [prefix + name for name in (key+".glb", "stage.age3d.at")]
            files += [prefix + v + suffix for v in DIRECTIONS
                      for suffix in (".age3d.at", ".png", "-report.json")]
    files += [f"{phase}/stage.age3d.at" for phase in PHASES]
    for variant in VARIANTS:
        files.append(f"studies/{variant}/stage.age3d.at")
        for key in STUDIES:
            base = f"studies/{variant}/{key}"
            files += [base+ext for ext in (".age3d.at", ".glb", "/report.json")]
            files += [f"{base}/{view}.png" for view in VIEWS]
    files += [f"studies/{key}{ext}" for key in STUDIES for ext in (".png", ".at")]
    return {name:digest(root/name) for name in files}


def evaluate(root, exe=AGE):
    root, exe = Path(root).resolve(), Path(exe).resolve()
    validation = verify(root, exe, previous=root.parent/"nose-v2")
    people = {key: inspect_actor(root, key, exe) for key in CENTRES}
    lights = lighting(root, exe, render=False)
    studies = inspect_studies(root, exe)
    counts = dict(people=validation["frame_count"], lights=len(CENTRES)*len(PHASES)*len(DIRECTIONS),
                  studies=len(STUDIES)*len(VARIANTS)*len(VIEWS))
    return dict(version=3, people=people, lights=lights, studies=studies, validation=validation,
                frame_count=sum(counts.values()), frames_by_section=counts, files_sha256=fingerprints(root))


def main():
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    cli.add_argument("--exe", type=Path, default=AGE)
    cli.add_argument("--write", action="store_true", help="Exclusively create report.json")
    args = cli.parse_args()
    path = args.root/"report.json"
    if args.write and path.exists():
        raise FileExistsError(path)
    expected = None if args.write else read_json(path)
    result = json.loads(json.dumps(evaluate(args.root, args.exe), allow_nan=False))
    if args.write:
        write_json(path, result)
    else:
        require(expected == result, "Changed V3 measurements, assets or screenshots")
    print(result["frame_count"], "frames", "written" if args.write else "verified", path)


if __name__ == "__main__":
    main()
