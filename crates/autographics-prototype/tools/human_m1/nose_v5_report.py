"""Verify the 84 V5 comparison frames and measure both releases against the same AI plates."""
from argparse import ArgumentParser
import json
from math import isfinite
from pathlib import Path

from bake import AGE, write_json
from mv_measure import digest, read_json
from nose_anatomy import LIMITS
from nose_v5_mesh import BOUNDS,K
from nose_v4_report import measure_views, preserved, validate_study
from nose_v5_review import FRAMES, PEOPLE, PHASES, VIEWS, cases, evidence_paths
from nose_views import VIEWS as SHOTS
from verify import require
from verify_nose import _actions, _compare, _frames, _glb


def actor_pair(root, key, folders, exe):
    """Check final meshes and animation without assuming identical vertex/index buffers."""
    meshes, records, clips = [], {}, []
    for phase, folder in zip(PHASES, folders):
        require(digest(folder/"stage.age3d.at") == digest(root/"stage.age3d.at"), "Stage drift")
        frames, stats = _frames(folder, key, exe)
        path = folder/(key+".glb")
        mesh, details = _glb(path, stats)
        details["actions"] = _actions(key, mesh)
        # Remeshing changes accessor offsets. Compare only the actual binding
        # matrices and animation key streams, not the whole layout or UV buffer.
        streams = preserved(path)
        clips.append({k:v for k,v in streams.items() if k.startswith(("bind_", "clip_"))})
        records[phase] = dict(mesh=details, inspection=frames)
        meshes.append(mesh)
    require(clips[0] == clips[1] and clips[0], f"{key}: changed bind matrices or clip keys")
    old, new = (records[p]["mesh"] for p in PHASES)
    delta = {k:new[k]-old[k] for k in ("vertices", "triangles", "glb_bytes")}
    a, b = (records[p]["inspection"] for p in PHASES)
    require((a["backend"], a["adapter"]) == (b["backend"], b["adapter"]), f"{key}: different adapter")
    require(any(a["png_sha256"][v] != b["png_sha256"][v] for v in VIEWS),
            f"{key}: unchanged close-ups")
    return dict(**records, delta=delta, same_renderer=True, animation_sha256=clips[0],
                protected_max=_compare(key,*meshes))


def validate_controls(record, key):
    require(record["version"] == 5, f"{key}: expected V5 parameters")
    controls = record["parameters"]
    require(isinstance(controls,dict) and set(controls) == set(LIMITS) | {"residual","lining"}
            and isinstance(controls["residual"],list) and len(controls["residual"])==K
            and set(controls["lining"])==set(BOUNDS), f"{key}: incomplete V5 axes")
    require(all(type(x) in (float,int) and isfinite(x)
                for x in [*(controls[k] for k in LIMITS), *controls["residual"]]),
            f"{key}: non-finite parameter")
    for data,limits in ((controls,LIMITS),(controls["lining"],BOUNDS)):
        require(all(type(data[n]) in (float,int) and lo<=data[n]<=hi for n,(lo,hi) in limits.items()),
                f"{key}: invalid control")
    require(all(abs(x)<=2.5 for x in controls["residual"]),f"{key}: invalid coefficient")


def check_case(root, exe, shape, validation, key, params, plate, dirs):
    previous = root.parent/"nose-v4-final"
    adult = key in PEOPLE
    prior = previous/dirs[1]
    folders = [root/f for f in dirs]
    control = read_json(root/params)
    validate_controls(control,key)
    require(digest(root/"basis"/(key+".npz"))==control["basis_sha256"]
            and shape[key]["glb_sha256"]==control["glb_sha256"],f"{key}: unpaired shape or dictionary")
    glb, scene = key+".glb", key+".age3d.at"
    require(control["source_sha256"] == digest(folders[0]/glb) == digest(prior/glb),
            f"{key}: not the V4 model")
    require(control["glb_sha256"] == digest(folders[1]/glb) != control["source_sha256"],
            f"{key}: stale or unchanged V5 GLB")
    require(control["reference_sha256"] == digest(root/plate) == digest(previous/plate),
            f"{key}: changed reference")
    require(control["renderer_sha256"] == digest(exe), f"{key}: changed AGE executable")
    require(control["scene_sha256"] == digest(folders[0]/scene) == digest(folders[1]/scene),
            f"{key}: changed camera or lighting")
    require(digest(folders[0]/"stage.age3d.at") == digest(folders[1]/"stage.age3d.at"),
            f"{key}: changed stage")
    if adult:
        require(digest(folders[0]/(key+".json")) == digest(folders[1]/(key+".json")),
                f"{key}: changed camera source")
        validation["people"][key] = actor_pair(root, key, folders, exe)
    else:
        before, after = [validate_study(f, key, exe) for f in folders]
        require(all(before[k] == after[k] for k in ("adapter","backend","ssaa","size")),
                f"{key}: mismatched study renderer")
        validation["studies"][key] = dict(before=before, after=after)
    item = measure_views(key, root/plate, folders, mandatory=adult)
    # V4's observer includes literal generation names only in unmeasured rows.
    names = dict(reference="AI 参考",before="V4",after="V5")
    for view, missing in item["skipped"].items():
        sources = "、".join(names[phase] for phase in missing)
        item["views"][view]["note"] = sources+"的轮廓分割不稳定，保留目视对照，未计入均值。"
    item.update(summary=shape[key]["summary"], parameters=control["parameters"],
                actor=control["actor"], control_sha256=digest(root/params),
                reference_sha256=control["reference_sha256"], source_sha256=control["source_sha256"],
                glb_sha256=control["glb_sha256"], scene_sha256=control["scene_sha256"])
    if not adult:
        item["label"] = control["label"]
    return item


def evaluate(root, exe=AGE):
    root,exe = Path(root).resolve(),Path(exe).resolve()
    shape = read_json(root/"shape.json")
    read_json(root/"holdout.json")
    validation = dict(people={}, studies={})
    report = dict(version=5, people={}, studies={}, renderer_sha256=digest(exe), validation=validation)
    for case in cases():
        key = case[0]
        section = "people" if key in PEOPLE else "studies"
        report[section][key] = check_case(root,exe,shape,validation,*case)
    counts = dict(people=sum(row[p]["inspection"]["frames"] for row in validation["people"].values()
                             for p in PHASES),
                  studies=sum(row[p]["frames"] for row in validation["studies"].values() for p in PHASES))
    require(counts == FRAMES, "Incomplete V5 comparisons")
    validation["frame_count"] = counts["people"]
    files = {name:digest(root/name) for name in evidence_paths()}
    files["stage.age3d.at"] = digest(root/"stage.age3d.at")
    # When the input freeze is available compare all 42 baseline images, not
    # just their model hashes. This detects a stale V4 capture before review.
    baseline = root/"baseline.json"
    if baseline.is_file():
        frozen = read_json(baseline)
        for key, _, _, _ in cases():
            section = "people" if key in PEOPLE else "studies"
            capture = validation[section][key]["before"]
            if key in PEOPLE:
                capture = capture["inspection"]
            require(frozen[key]["model"] == report[section][key]["source_sha256"]
                    and frozen[key]["frames"] == capture["png_sha256"], f"{key}: V4 baseline drift")
        files["baseline.json"] = digest(baseline)
    for phase in PHASES:
        for key in PEOPLE:
            for i, shot in enumerate(SHOTS):
                name = f"{phase}/{key}/masks/{i:03d}-00.png"
                files[name] = validation["people"][key][phase]["inspection"]["mask_sha256"][shot]
    report.update(frames_by_section=counts, frame_count=sum(counts.values()), files_sha256=files)
    return report


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--exe", type=Path, default=AGE)
    parser.add_argument("--write", action="store_true", help="Create a new report, never replace one")
    args = parser.parse_args()
    path = args.root/"report.json"
    if args.write and path.exists():
        raise FileExistsError(path)
    expected = None if args.write else read_json(path)
    result = json.loads(json.dumps(evaluate(args.root, args.exe), allow_nan=False))
    if args.write:
        write_json(path, result)
    else:
        require(result == expected, "V5 assets or measurements changed")
    print(result["frame_count"], "AGE frames", "written" if args.write else "verified", path)


if __name__ == "__main__":
    main()
