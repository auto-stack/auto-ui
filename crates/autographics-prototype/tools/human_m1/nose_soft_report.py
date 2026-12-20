"""Read-only AGE nose V2 replay audit. --write exclusively creates report.json."""
from argparse import ArgumentParser
import json
import math
import struct
from numbers import Real
from pathlib import Path

from bake import AGE, write_json
from mv_measure import digest, read_json, rgb
import nose_contours
from nose_fit import CALIBRATE, VIEWS, observed, reference
from nose_report import compare, recess
from nose_soft import contours, limits
from nose_soft_fit import provenance, measure, loss
from nose_views import CENTRES
from verify import require
from verify_nose import verify

PHASES = ("before", "after")
FIELDS = ("ratio", "curve", "turn", "threshold", "stability", "asymmetry")


def check_errors(errors, label):
    require(set(errors) == set(CALIBRATE), f"{label}: wrong measured views")
    for view in CALIBRATE:
        data = errors[view]
        for k in FIELDS:
            value = data.get(k)
            require(isinstance(value, Real) and not isinstance(value, bool)
                    and math.isfinite(value) and value >= 0,
                    f"{label}: bad {view}/{k}")
        require(data["stability"] <= 1, f"{label}: bad {view} stability")


def winner(search, record):
    accepted = [a for a in search["attempts"] if "rejected" not in a]
    require(accepted and all(type(a["score"]) in (int, float) and math.isfinite(a["score"])
                             for a in accepted), "No valid scored search")
    matches = [a for a in accepted if a["trial"] == record["trial"]]
    require(len(matches) == 1, "No unique matching trial")
    best = matches[0]
    require(best["score"] == min(a["score"] for a in accepted), "Winner is not a minimum")
    require(best["parameters"] == record["parameters"] and best["glb_sha256"] == record["glb_sha256"],
            "Selected trial does not match controls or GLB")
    return best


def comparison(view, readings, curves, errors):
    row = compare(view, readings)
    if view not in CALIBRATE:
        return row
    for phase in PHASES:
        actual = errors[phase][view]
        pair = nose_contours.compare(curves["reference"][view], curves[phase][view])
        require(pair["ok"], f"{phase}/{view}: {pair['reason']}")
        for expected, value, field in (
            (row["ratio_mae"][phase], actual["ratio"], "ratio"),
            (100 * pair["error"], actual["curve"], "curve"),
            (pair.get("curvature_deg", 0), actual["turn"], "turn"),
            (100 * pair.get("asymmetry", 0), actual["asymmetry"], "asymmetry"),
        ):
            require(math.isclose(expected, value, abs_tol=1.e-8), f"{phase}/{view}: {field} mismatch")
    old, new = (errors[p][view] for p in PHASES)
    profile = view == "profile"
    row["extra_mae"] = dict(label="侧面轮廓平均绝对差" if profile else "双孔径向轮廓平均绝对差",
                            unit="百分点", before=old["curve"], after=new["curve"])
    ratio_stability = row["min_stability"]
    row["ratio_stability"] = ratio_stability
    row["min_stability"] = min(ratio_stability, old["stability"], new["stability"])
    if profile:
        row["note"] += f" 侧面转角平均绝对差 {old['turn']:.2f}° → {new['turn']:.2f}°。"
    else:
        row["note"] += f" 左右差异的平均绝对误差 {old['asymmetry']:.2f} → {new['asymmetry']:.2f} 个百分点。"
    row["note"] += (f" 改变分割阈值时的轮廓敏感度 {old['threshold']:.2f} → "
                    f"{new['threshold']:.2f} 个百分点。")
    if row["min_stability"] < .30 <= ratio_stability:
        row["note"] += " 轮廓稳定度偏低，仅作趋势参考。"
    return row


def unchanged_attributes(path):
    """Compare all GLB metadata and bytes except the explicit V2 edit set."""
    data = path.read_bytes()
    length = struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20:20+length])
    binary = bytearray(data[28+length:])
    doc["asset"].pop("copyright")
    prim = doc["meshes"][0]["primitives"][0]
    changed = [prim["attributes"][k] for k in ("POSITION", "NORMAL")]
    changed.extend(target["NORMAL"] for target in prim["targets"])
    for index in changed:
        field = doc["accessors"][index]
        view = doc["bufferViews"][field["bufferView"]]
        start = view.get("byteOffset", 0) + field.get("byteOffset", 0)
        size = field["count"] * 12
        require(field["type"] == "VEC3" and field["componentType"] == 5126
                and not view.get("byteStride") and start + size <= len(binary), "Packed AGE ABI")
        binary[start:start+size] = bytes(size)
    return doc, binary


def evaluate(root, exe=AGE):
    root = Path(root).resolve()
    validation = verify(root, exe, previous=root.parent/"nose-v1")
    transfer = root/"transfer.json"
    transfer_data = read_json(transfer)["people"]
    report = dict(version=2, people={}, frame_count=validation["frame_count"],
                  validation=validation, transfer_sha256=digest(transfer))
    for key in CENTRES:
        path = root/"controls"/(key+".at")
        rec = read_json(path)
        require(rec["version"] == 2 and rec["actor"] == key, f"{key}: wrong controls")
        limits(rec["parameters"])
        require(all(rec[k] == v for k, v in provenance(root, key, exe).items()),
                f"{key}: stale controls or renderer")
        require(digest(root/"refs"/(key+".png")) == rec["reference_sha256"], f"{key}: AI plate")
        require(digest(root/"after"/(key+".glb")) == rec["glb_sha256"], f"{key}: GLB changed")
        search = root/"trials"/key/"search.json"
        run = read_json(search)
        best = winner(run, rec)
        require(unchanged_attributes(root/"before"/(key+".glb")) ==
                unchanged_attributes(root/"after"/(key+".glb")), "Unexpected GLB edit")
        goal = reference(root, key)
        targets, before = contours(root, key)
        curves = dict(reference=targets, before=before,
                      after={v: nose_contours.describe(rgb(root/"after"/key/(v+".png")), v)
                             for v in CALIBRATE})
        readings = {"reference": goal}
        errors = {"without_scan": transfer_data[key]["without_scan"]}
        for phase in PHASES:
            readings[phase] = observed(root/phase, key, VIEWS)
            errors[phase] = measure(root/phase, key, goal, targets)
        for phase, values in errors.items():
            check_errors(values, f"{key}/{phase}")
        require(errors["before"] == run["before"], "Unpaired baseline")
        for attempt in run["attempts"]:
            if "score" in attempt:
                require(loss(attempt["errors"], errors["before"]) == attempt["score"], "Score mismatch")
        t = transfer_data[key]
        off = run["without_scan"]
        off_dir = search.parent/"without_scan"
        require(t["control_sha256"] == digest(path) and t["with_scan"] == errors["after"]
                and t["trial"] == rec["trial"], "Transfer mismatch")
        require(off["parameters"] == dict(rec["parameters"], scan=0.)
                and off["glb_sha256"] == t["scan_off_sha256"] == digest(off_dir/(key+".glb"))
                and measure(off_dir, key, goal, targets) == off["errors"] == errors["without_scan"],
                "Unpaired ablation")
        require(errors["after"] == best["errors"], f"{key}: replay differs from chosen trial")
        views = {v: comparison(v, readings, curves, errors) for v in VIEWS}
        report["people"][key] = dict(
            views=views, readings=readings, curve_readings=curves, errors=errors,
            depth_proxy_mm={p: recess(root/p/(key+".glb")) for p in PHASES},
            control_sha256=digest(path), reference_sha256=rec["reference_sha256"],
            search_sha256=digest(search), trial=rec["trial"], score=best["score"],
            parameters=rec["parameters"])
        print(key, rec["trial"], "verified", len(CALIBRATE), "measured views")
    return report


def main():
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    cli.add_argument("--write", action="store_true", help="Create a new report, never overwrite")
    cli.add_argument("--exe", type=Path, default=AGE)
    args = cli.parse_args()
    path = args.root/"report.json"
    if args.write and path.exists():
        raise FileExistsError(path)
    expected = None if args.write else read_json(path)
    result = evaluate(args.root, args.exe.resolve())
    # Normalize tuples before comparing with a read-back JSON object.
    result = json.loads(json.dumps(result, allow_nan=False))
    if args.write:
        write_json(path, result)
    else:
        require(result == expected, "Changed V2 report")
    print(result["frame_count"], "AGE frames", "written" if args.write else "verified", path)


if __name__ == "__main__":
    main()
