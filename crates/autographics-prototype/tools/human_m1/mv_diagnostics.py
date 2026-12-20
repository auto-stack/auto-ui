"""Read-only diagnostics. Use only after freezing and scoring a full cohort."""
import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
from statistics import fmean


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def checked(path, expected):
    if sha256(path.read_bytes()).hexdigest() != expected:
        raise ValueError("Changed asset: " + str(path))


def inspect(root):
    data = read(root / "fit-report.json")
    people = data["people"]
    frozen = read(root / "frozen.json")
    adjusted = read(root / "matched/angles.json")
    if set(people) != set(frozen["presets"]) or set(people) != set(adjusted):
        raise ValueError("Expected the same subjects for both cameras")
    print("Visible features, counted once for each actor, reference and both AGE versions")
    for name in ("face", "profile", "front", "side", "oblique", "back"):
        print(name, sum(p["views"][name]["n"] for p in people.values()))
    for group in (("f1", "m1", "f2", "m2"), ("c1", "c2", "s1", "s2")):
        print(*group)
        for area in data["aggregate"]:
            print(area, *(round(fmean(people[k]["summary"][area][s] for k in group), 4)
                          for s in ("before", "after")))

    print("Mean separation across 12 frontal ratios: reference, before, after")
    for i, j in (("f1", "f2"), ("m1", "m2"), ("f2", "s1"), ("m2", "s2")):
        a, b = (people[key]["views"]["face"]["values"] for key in (i, j))
        if len(a) != 12 or a.keys() != b.keys():
            raise ValueError("Incomplete frontal pair")
        print(i, j, *(round(100*fmean(abs(a[k][s]-b[k][s]) for k in a), 3)
                      for s in ("reference", "before", "after")))

    print("Supplemental matched camera: azimuth, before, after")
    for key, test in adjusted.items():
        checked(root / "controls" / (key + ".at"), frozen["presets"][key])
        obs = people[key]["observations"]
        target = obs["reference"]["oblique"]
        angle = 45*target["yaw_deg"]/obs["before"]["oblique"]["yaw_deg"]
        if not math.isclose(angle, test["azimuth_deg"]):
            raise ValueError("Unexpected camera angle: " + key)
        metric = test["metric"]
        for phase in ("before", "after"):
            rec = test["measurements"][phase]
            checked(root / "matched" / phase / key / "matched.png", rec["sha256"])
            score = 100*fmean(abs(rec["features"][k]-target["features"][k])
                              for k in metric["values"])
            if metric["n"] != 12 or len(metric["values"]) != 12 or not math.isclose(score, metric[phase]):
                raise ValueError("Changed camera measurements: " + key)
        print(key, round(angle, 1), round(metric["before"], 3), round(metric["after"], 3))
    print("Mean", *(round(fmean(t["metric"][s] for t in adjusted.values()), 3)
                    for s in ("before", "after")))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    inspect(parser.parse_args().root)
