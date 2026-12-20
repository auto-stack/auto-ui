"""Read back the V4 paired adults, detailed study heads and four lighting directions."""
from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path
from statistics import fmean
import struct

from bake import AGE, call, write_json
from mv_measure import digest, read_json, rgb
from nose_contours import compare as curve_difference, describe
from nose_fine import plate
from nose_fit import CALIBRATE, FEATURES, VIEWS, box, observed
from nose_lights4 import DIRECTIONS, MASK, run as lighting
from nose_soft_report import PHASES, check_errors, comparison
from nose_v4_review import DOWNLOADS, STUDIES, VARIANTS
from nose_v4_evidence import additional, VIEWS4, PAIRS
from nose_views import CENTRES, VIEWS as SHOTS
from verify import require
from verify_nose import verify


def preserved(path):
    """Hash the actual UV, topology, binding and animation buffers, excluding new shading."""
    blob = path.read_bytes()
    length = struct.unpack_from("<I", blob, 12)[0]
    doc = json.loads(blob[20:20+length])
    data = memoryview(blob)[28+length:]
    mesh, = doc["meshes"]
    prim, = mesh["primitives"]
    streams = dict(indices=prim["indices"])
    for field in ("TEXCOORD_0", "WEIGHTS_0", "JOINTS_0"):
        streams[field] = prim["attributes"][field]
    for i, target in enumerate(prim["targets"]):
        streams[f"morph_position_{i}"] = target["POSITION"]
    for i, skin in enumerate(doc["skins"]):
        streams[f"bind_{i}"] = skin["inverseBindMatrices"]
    for i, clip in enumerate(doc["animations"]):
        for j, channel in enumerate(clip["samplers"]):
            for field in ("input", "output"):
                streams[f"clip_{i}_{j}_{field}"] = channel[field]
    metadata = {k:doc[k] for k in ("nodes", "animations", "skins")}
    metadata.update(weights=mesh.get("weights"), names=mesh.get("extras", {}).get("targetNames"))
    result = {}
    for key, index in streams.items():
        accessor = doc["accessors"][index]
        view = doc["bufferViews"][accessor["bufferView"]]
        start = view.get("byteOffset", 0)
        stop = start + view["byteLength"]
        require(0 <= start < stop <= len(data) and view["buffer"] == 0, f"{path}: malformed {key}")
        metadata[key] = (accessor, view)
        result[key] = sha256(data[start:stop]).hexdigest()
    result["layout"] = sha256(json.dumps(metadata, sort_keys=True, allow_nan=False).encode()).hexdigest()
    return result


def measure_views(key, plate_path, folders, mandatory):
    """Keep a common mask of usable views across both versions. Never zero-fill misses."""
    goal, target = plate(plate_path)
    readings, curves = {"reference":goal}, {"reference":target}
    errors = {stage:{} for stage in PHASES}
    for phase, folder in zip(PHASES, folders):
        readings[phase] = observed(folder, key, VIEWS)
        curves[phase] = {v:describe(rgb(folder/key/(v+".png")), v) for v in CALIBRATE}

    rows, missing = {}, {}
    labels = dict(reference="AI 参考", before="V3", after="V4")
    for v in VIEWS:
        if v in CALIBRATE:
            failed = {s: (r[v].get("reason") or curves[s][v].get("reason") or "segmentation")
                      for s,r in readings.items() if not r[v]["ok"] or not curves[s][v]["ok"]}
            if failed:
                require(not mandatory, f"{key}/{v}: missing required observation {failed}")
                missing[v] = failed
                text = "、".join(labels[s] for s in failed)
                rows[v] = dict(box=box(v), method="visual", metrics=[],
                               note=text+"的轮廓分割不稳定，保留目视对照，未计入均值。")
                continue
            for phase in PHASES:
                pair = curve_difference(target[v], curves[phase][v])
                require(pair["ok"], f"{key}/{v}: mismatched curves")
                errors[phase][v] = dict(
                    ratio=fmean(100*abs(goal[v]["features"][n]-readings[phase][v]["features"][n])
                                for n in FEATURES[v]),
                    curve=100*pair["error"], turn=pair.get("curvature_deg", 0.),
                    threshold=100*pair["threshold_mae"], stability=pair["stability"],
                    asymmetry=100*pair.get("asymmetry", 0.))
        rows[v] = comparison(v, readings, curves, errors)

    if mandatory:
        for phase in PHASES:
            check_errors(errors[phase], key+"/"+phase)
    means = {phase:{metric:fmean(x[metric] for x in cases.values()) if cases else None
                    for metric in ("ratio","curve")} for phase,cases in errors.items()}
    usable = [view for view in CALIBRATE if view not in missing]
    print(key, "measured", usable, "visual-only failures", missing, means, flush=True)
    return dict(views=rows, readings=readings, curve_readings=curves, errors=errors,
                averages=means, measured_views=usable, skipped=missing)


def validate_study(folder, key, exe):
    """Verify the six AGE checks and the loaded GLB/scene package for a detail model."""
    report = read_json(folder/key/"report.json")
    live = call(exe, folder, "validate", key+".age3d.at")
    require(live["passed"] and report["passed"] and live["stats"] == report["stats"]
            and report["size"] == live["size"], f"{folder}/{key}: stale AGE capture")
    require([s["name"] for s in live["shots"]] == [s["name"] for s in report["shots"]]
            and sorted(s["name"] for s in report["shots"]) == sorted(VIEWS),
            f"{folder}/{key}: study camera set")
    digests = {}
    for shot, camera in zip(report["shots"], live["shots"]):
        name = shot["name"]
        require(shot["file"] == name+".png" and not shot["inspection"]["failures"]
                and any(n > 0 for n in shot["subjects"].values())
                and abs(camera["time"]-shot["time"]) < 1.e-6, f"{key}/{name}: failed AGE shot")
        image = folder/key/(name+".png")
        require(list(rgb(image).shape[1::-1]) == report["size"], f"{image}: incorrect size")
        digests[name] = digest(image)
    return dict(backend=report["backend"], adapter=report["adapter"], ssaa=report["ssaa"],
                size=report["size"], frames=len(digests), png_sha256=digests,
                world_sha256=live["stats"]["sha256"])


def check_case(root, key, exe, shape, validation):
    actor = key in CENTRES
    old = root.parent/"nose-v3"
    if actor:
        control = root/"controls"/(key+".at")
        plate_path = Path("refs")/(key+".png")
        folders = [root/s for s in PHASES]
        original = old/"after"/(key+".glb")
    else:
        control = root/"studies"/(key+".at")
        plate_path = Path("studies")/(key+".png")
        folders = [root/"studies"/s for s in VARIANTS]
        original = old/"studies"/"detail"/(key+".glb")

    rec = read_json(control)
    before, after = [folder/(key+".glb") for folder in folders]
    recipe = key+".age3d.at"
    require(rec["source_sha256"] == digest(before) == digest(original), f"{key}: V3 input mismatch")
    require(rec["glb_sha256"] == digest(after), f"{key}: V4 model mismatch")
    require(rec["reference_sha256"] == digest(root/plate_path) == digest(old/plate_path),
            f"{key}: reference mismatch")
    require(rec["renderer_sha256"] == digest(exe), f"{key}: different renderer")
    require(rec["scene_sha256"] == digest(folders[0]/recipe) == digest(folders[1]/recipe),
            f"{key}: scene or camera changed")
    require(digest(folders[0]/"stage.age3d.at") == digest(folders[1]/"stage.age3d.at"),
            f"{key}: stage changed")

    if actor:
        evidence = validation["people"][key]
        require(evidence["same_renderer"], f"{key}: device mismatch")
        streams = preserved(before)
        require(streams == preserved(after), f"{key}: topology, UV, skin or animation changed")
        evidence["preserved_sha256"] = streams
    else:
        first, second = [validate_study(folder, key, exe) for folder in folders]
        require(all(first[k] == second[k] for k in ("adapter","backend","ssaa","size")),
                f"{key}: different study render settings")
        validation["studies"][key] = dict(before=first, after=second)

    item = measure_views(key, root/plate_path, folders, mandatory=actor)
    item.update(summary=shape[key]["summary"], parameters=rec["parameters"],
                control_sha256=digest(control), reference_sha256=rec["reference_sha256"],
                source_sha256=rec["source_sha256"], glb_sha256=rec["glb_sha256"],
                scene_sha256=rec["scene_sha256"])
    if not actor:
        item["label"] = rec["label"]
    return item


def fingerprints(root):
    files = [*DOWNLOADS, "lighting.json", "stage.age3d.at"]
    for folder,key in additional():
        stem = f"{folder}/{key}"
        files += [folder+"/stage.age3d.at", stem+".glb", stem+".age3d.at", stem+"/report.json"]
        files += [stem+"/"+view+".png" for view in VIEWS4]
    for phase in PHASES:
        files.append(phase+"/stage.age3d.at")
        for key in CENTRES:
            stem = f"{phase}/{key}"
            files += [stem+e for e in (".glb", ".age3d.at", "/report.json")]
            files += [f"{stem}/{v}.png" for v in SHOTS]
            files += [f"{stem}/masks/{i:03d}-00.png" for i in range(len(SHOTS))]
            light = f"lights/{phase}/{key}/"
            files += [light+n for n in (key+".glb", "stage.age3d.at", MASK)]
            files += [light+v+ext for v in DIRECTIONS for ext in (".age3d.at", ".png", "-report.json")]
    for key in CENTRES:
        files += [f"refs/{key}.png",f"controls/{key}.at"]
    for variant in VARIANTS:
        files.append(f"studies/{variant}/stage.age3d.at")
        for key in STUDIES:
            stem = f"studies/{variant}/{key}"
            files += [stem+e for e in (".glb", ".age3d.at", "/report.json")]
            files += [f"{stem}/{v}.png" for v in VIEWS]
    files += [f"studies/{key}{ext}" for key in STUDIES for ext in (".at", ".png")]
    return {name:digest(root/name) for name in files}


def evaluate(root, exe=AGE):
    root, exe = Path(root).resolve(), Path(exe).resolve()
    shape = read_json(root/"shape.json")
    calibration=read_json(root/"calibration.json")
    for folder,key in additional():
        source=root/folder
        item=read_json(source/key/"report.json")
        require(item["passed"] and [s["name"] for s in item["shots"]]==list(VIEWS4)
                and item["stats"]==call(exe,source,"validate",key+".age3d.at")["stats"],
                "Invalid control capture")
        glb=digest(source/(key+".glb"))
        pixels={v:digest(source/key/(v+".png")) for v in VIEWS4}
        if folder.startswith("trials/"):
            rec=shape[key]["isolated"][source.name]
            require(glb==rec["sha256"] and pixels==rec["images"],"Changed isolation")
        else:
            rec=calibration[PAIRS[key]]["photo_to_age"]
            require(glb==rec["glb_sha256"] and pixels==rec["frames"],"Changed photo projection")
    validation = verify(root, exe, previous=root.parent/"nose-v3")
    validation["studies"] = {}
    people = {key:check_case(root, key, exe, shape, validation) for key in CENTRES}
    cases = {key:check_case(root, key, exe, shape, validation) for key in STUDIES}
    lights = lighting(root, exe, render=False)
    counts = dict(people=validation["frame_count"],
                  studies=sum(info["frames"] for case in validation["studies"].values() for info in case.values()),
                  lights=sum(len(v["records"]) for actor in lights.values() for v in actor.values()))
    counts.update(isolated=16,photo_fit=8)
    require(counts == dict(people=48, studies=36, lights=16, isolated=16, photo_fit=8), "Incomplete V4 frames")
    return dict(version=4, people=people, studies=cases, lights=lights, validation=validation,
                renderer_sha256=digest(exe), frame_count=sum(counts.values()),
                frames_by_section=counts, files_sha256=fingerprints(root))


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--exe", type=Path, default=AGE)
    parser.add_argument("--write", action="store_true", help="Create report.json without overwriting an existing one")
    args = parser.parse_args()
    path = args.root/"report.json"
    if args.write and path.exists():
        raise FileExistsError(path)
    expected = None if args.write else read_json(path)
    result = json.loads(json.dumps(evaluate(args.root, args.exe), allow_nan=False))
    if args.write:
        write_json(path, result)
    else:
        require(result == expected, "V4 evidence changed")
    print(result["frame_count"], "AGE frames", "written" if args.write else "verified", path)


if __name__ == "__main__":
    main()
