"""Offline verification of the small AGE M1 reference extract. No runtime dependencies."""
import argparse
from copy import deepcopy
import hashlib
import json
import math
from pathlib import Path

HERE = Path(__file__).resolve().parent
SAMPLE = HERE / "cn-adults.at"

# Fingerprints computed from the published rows, independently of the Atom files.
# Input = compact JSON arrays. Body uses mm and tenths of kg, GB uses mm,
# SizeChina and Wang use hundredths of a length unit. See the accompanying note.
DIGESTS = {
    "cases": "36349bc37195b9dacbe329e21d858c111cbc14f81fc0f2bbc0c5feb2b5bef20d",
    "head": "a74ec69bc293982ef4362dfd14e55d34769fc4e36e283a401edab218c262668b",
    "holdout": "b5941c637863f361cfb92db7e2ef0c31056f0db6f546ee30a1cec30923ed278e",
    "pilot": "a8bd9751931d887fcef5753be72ff177610b4c797097f398f8b01e555f9c7079",
}

BODY = ("height_mm", "mass_kg", "waist_mm", "hip_mm")
FIT = ("head_breadth_mm", "head_height_mm", "ipd_mm", "alare_mm", "lower_face_mm")
CHECK = ("face_width_mm", "profile_depth_mm")
EXTERNAL = ("face_width_mm", "glabella_depth_mm", "nasion_depth_mm")
SEXES = ("female", "male")
ORDER = ("f1", "m1", "f2", "m2")


def require(ok, error):
    if not ok:
        raise ValueError(error)


def unique(pairs):
    out = dict(pairs)
    require(len(pairs) == len(out), "duplicate Atom key")
    return out


def load(path):
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)


def scaled(n, factor=1):
    require(type(n) in (float, int) and math.isfinite(n) and n > 0, f"invalid value {n}")
    value = n * factor
    require(abs(value - round(value)) < 1e-8, f"unexpected precision {n}")
    return round(value)


def extract(row, names, factor=1):
    require(set(row) == set(names), f"expected measurements {names}, got {list(row)}")
    return [scaled(row[k], factor) for k in names]


def check_rows(key, rows):
    digest = hashlib.sha256(json.dumps(rows, separators=(",", ":")).encode()).hexdigest()
    require(digest == DIGESTS[key], f"{key} does not match the reviewed measurements")
    return digest


def verify(data, pilot=None):
    require(data["format"] == "age.research.cn-adults.v1", "incompatible sample")
    require(set(data["cases"]) == set(ORDER), "wrong body cases")
    require(set(data["landmarks"]) == set(BODY + FIT + CHECK + EXTERNAL), "landmark mismatch")
    require(set(data["head"]) == set(data["holdout"]) == set(SEXES), "wrong sex group")
    for key, band, unit, stat in (
        ("cases", [20, 59], "cm", "group_mean"),
        ("head", [18, 70], "mm", "group_mean"),
        ("holdout", [18, 30], "mm", "measurement_on_average_mesh"),
    ):
        meta = data["sources"][key]
        require(meta["age_range_years"] == band and meta["source_length_unit"] == unit
                and meta["statistic"] == stat, f"wrong age group, unit or statistic in {key}")
    require(data["sources"]["cases"]["source_mass_unit"] == "kg", "missing mass unit")
    eligible = []
    body = []
    for case in ORDER:
        item = data["cases"][case]
        low, high = item["age_band"]
        require(item["age_years"] == (low + high) / 2, f"bad midpoint for {case}")
        if 18 <= low <= high <= 30:
            eligible.append(case)
        row = item["body"]
        require(set(row) == set(BODY), f"wrong fields for {case}")
        body.append([case, item["sex"], low, high,
                     *(scaled(row[k], 10 if k == "mass_kg" else 1) for k in BODY)])
    heads, independent = [], []
    for sex in SEXES:
        h = data["head"][sex]
        heads.append([sex, *extract(h["fit"], FIT), *extract(h["check"], CHECK)])
        independent.append([sex, *extract(data["holdout"][sex], EXTERNAL, 100)])
    hashes = {key: check_rows(key, values) for key, values in
              (("cases", body), ("head", heads), ("holdout", independent))}
    if pilot is not None:
        require(pilot["format"] == "age.research.head_measurements.v1"
                and pilot["source"]["doi"] == "10.54941/ahfe1001927"
                and pilot["unit"] == "mm" and pilot["unit_note"], "wrong pilot metadata")
        labels = ("head_breadth", "interpupillary_distance", "alare_distance")
        rows = [[g["category"], *(scaled(g[k], 100) for k in labels)] for g in pilot["groups"]]
        hashes["pilot"] = check_rows("pilot", rows)
    return {
        "verified_reference_digests": hashes,
        "values": {"body": len(body) * len(BODY), "fit": len(heads) * len(FIT),
                   "withheld": len(heads) * len(CHECK), "external": len(independent) * len(EXTERNAL),
                   "pilot": 15 if pilot is not None else 0},
        "external_eligible_cases": eligible,
        "external_statistic": data["sources"]["holdout"]["statistic"],
        "pilot_unit_confirmed_by_original_table": False,
        "scope": "offline reference integrity only; no inference about model accuracy"
    }


def verify_rejections(data):
    """Use in-memory copies so the files being reviewed cannot be damaged."""
    cases = (
        ("head.female.fit.face_width_mm", 144),
        ("head.male.check.profile_depth_mm", 212),
        ("cases.f1.body.height_mm", 160.6),
        ("cases.f2.age_years", 22),
        ("cases.m2.body.mass_kg", float("nan")),
        ("sources.cases.source_length_unit", "mm"),
        ("holdout.male.glabella_depth_mm", 209),
    )
    for path, value in cases:
        sample = deepcopy(data)
        cursor = sample
        *parts, name = path.split(".")
        for part in parts:
            cursor = cursor[part]
        cursor[name] = value
        try:
            verify(sample)
        except ValueError:
            continue
        raise ValueError(f"negative control unexpectedly accepted: {path}")
    return [path for path, _ in cases]


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--sample", type=Path, default=SAMPLE)
    cli.add_argument("--pilot", type=Path, help="also check the optional Wang five-group extract")
    cli.add_argument("--output", type=Path, help="optional JSON report")
    args = cli.parse_args()
    data = load(args.sample)
    report = verify(data, load(args.pilot) if args.pilot else None)
    report["rejected_negative_controls"] = verify_rejections(data)
    text = json.dumps(report, indent=2, allow_nan=False)
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(text + "\n", encoding="utf-8")
    print(text)


if __name__ == "__main__":
    main()
