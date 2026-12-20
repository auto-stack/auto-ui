"""Check revision.py exports and rendered pixels. --write creates a new record once."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import struct

import numpy as np
from PIL import Image

from review import ADULTS, AGES, VIEWS
from verify import TIMES, mesh_check, require

GROUPS = {"adults": ADULTS, "ages": AGES}
POSES = dict(TIMES, openprofile=1.8, open45=1.8)
BASE = dict(openprofile="profile", open45="oblique")


def load(path):
    return json.loads(path.read_text(encoding="utf8"))


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def person(root, key, info, expected):
    check = lambda ok, message: require(ok, key+" "+message)
    v = info["variant"]
    check(info == load(root / (key+"-metrics.json")) and v == expected, "metadata mismatch")
    check((key.startswith("c") and 0 < v["age"] < 18)
          or (key.startswith("s") and v["age"] >= 60)
          or (key in ADULTS and 18 <= v["age"] < 60), "unexpected age group")
    sex = "female" if key in ("f1", "f2", "c1", "s1") else "male"
    garment = "sport_two_piece" if sex == "female" else "trunks"
    check(v["sex"] == sex and v["wardrobe"] == ("tracksuit" if key in AGES else garment),
          "age group / wardrobe mismatch")
    blob = (root / (key+".glb")).read_bytes()
    check(len(blob) == info["glb_bytes"], "GLB byte count")
    result = mesh_check(blob, info)
    n, = struct.unpack_from("<I", blob, 12)
    doc = json.loads(blob[20:20+n])
    surface = doc["meshes"][0]
    check(surface["name"] == key, "wrong mesh identity")
    prim = surface["primitives"][0]

    def field(idx):
        acc = doc["accessors"][idx]
        view = doc["bufferViews"][acc["bufferView"]]
        return np.frombuffer(blob, "<f4", acc["count"]*3,
                             28+n+view.get("byteOffset", 0)).reshape(-1, 3)

    p = field(prim["attributes"]["POSITION"])
    rgb = field(prim["attributes"]["COLOR_0"])
    # Interior samples only. Reject a skin-coloured core on the tracksuit export.
    # This tests the diagnostic palette, not coverage at every extremity.
    y = (p[:, 1]-p[:, 1].min()) / (info["height_mm"]*.001)
    core = (y > .22) & (y < .68) & (np.abs(p[:, 0]) < .115)
    check(core.any(), "empty torso/leg mask")
    dark = float(np.mean(rgb[core, 0] < .36))
    if key in AGES:
        check(dark > .98, "tracksuit colour coverage")
    else:
        sections=info["section_check"]
        before=np.array(sections["waist_hip_before_mm"])
        after=np.array(sections["waist_hip_after_mm"])
        check(np.max(np.abs(before-after)) < .1, "waist or hip changed")
        check(abs(sections["volume_proxy_before_kg"]-sections["volume_proxy_after_kg"])<.25,
              "control mesh volume changed")
        if sex=="female":
            first,last=info["chest_pair_spacing_mm"]
            check(0 < last < first, "chest markers did not converge")
    check(abs(info["height_mm"] - info["reference_height_mm"]) < 5, "stature mismatch")
    excess = result["rendered_height_mm"] - info["height_mm"]
    check(-8 < excess < 150, "unexpected clothed silhouette height")
    jaw = info["jaw_control_mm"]
    check(jaw["lip_drop"] > 0 and -.231 * jaw["lip_drop"] <= jaw["chin_dz"] < 0
          and jaw["gnathion_dz"] < 0, "jaw movement or excessive pullback")
    check(info["coincident_max_delta"] <= 1.e-6, "seam disagreement")
    for pose in ("turn", "combined"):
        d = info["poses"][pose]
        check(d["continuous"]["length_error_p95"] < d["hard_joint"]["length_error_p95"],
              "neck seam comparison")
    jaw_delta = field(prim["targets"][0]["POSITION"])
    check(jaw_delta[:, 1].min() < -.001 and jaw_delta[:, 2].min() < 0, "no downward/back jaw")
    result.update(sha256=info["sha256"], glb_bytes=len(blob), wardrobe=v["wardrobe"],
                  age=v["age"], sex=sex, tracksuit_core_dark_fraction=dark,
                  height_mm=info["height_mm"], reference_height_mm=info["reference_height_mm"],
                  silhouette_minus_body_mm=excess, jaw_control_mm=jaw,
                  chin_pullback_fraction=-jaw["chin_dz"]/jaw["lip_drop"],
                  head_after_mm=info["head_after_mm"])
    return result


def frames(root, key, ssaa, wanted):
    folder = root / key
    report = load(folder / "report.json")
    recipe = load(root / (key+".json"))
    subjects = set(GROUPS.get(key, (key,)))
    size = (2048, 928) if key in GROUPS else (880, 1080)
    render_size = [x*ssaa for x in size]
    require(report["passed"] is True and report["render_size"] == render_size
            and (recipe["width"], recipe["height"]) == size, key+" resolution or failure")
    actors = [e for e in recipe["entities"] if e["id"] != "studio"]
    require({e["id"] for e in actors} == subjects and all(
        e["clip"] == "probe" and e["asset"]["source"] == e["id"]+".glb" for e in actors),
        key+" wrong subjects or probe")
    cameras = {s["name"]: s for s in recipe["shots"]}
    require(len(cameras) == len(recipe["shots"]) == len(report["shots"]) == len(wanted)
            and set(cameras) == {s["name"] for s in report["shots"]} == set(wanted), key+" shot list")
    hashes, stats, images = {}, {}, {}
    for row in report["shots"]:
        shot = row["name"]
        label = key+"/"+shot
        cam = cameras[shot]
        inspect = row["inspection"]
        require(row["file"] == shot+".png" and not inspect["failures"]
                and (inspect["width"], inspect["height"]) == size, label+" inspection")
        require(set(cam["subjects"]) == set(row["subjects"]) == subjects
                and min(row["subjects"].values()) > 0, label+" subject missing")
        require(abs(row["time"]-POSES.get(shot, 0)) < 1e-5
                and abs(cam["time"]-row["time"]) < 1e-5, label+" probe time")
        path = folder / row["file"]
        with Image.open(path) as im:
            require(im.format == "PNG" and im.size == size, label+" PNG size")
            img = np.array(im.convert("RGB"))
        require(np.ptp(img) > 12 and img.std() > 1, label+" blank image")
        hashes[shot] = digest(path)
        stats[shot] = dict(subject_pixels=row["subjects"], rgb_mean=float(img.mean()),
                           rgb_std=float(img.std()), edge_fraction=inspect["edge_fraction"],
                           time=row["time"], draw_calls=row["draw_calls"])
        if shot in POSES or shot in ("face", "profile", "oblique"):
            images[shot] = img
    motion = {}
    for shot in POSES.keys() & images.keys():
        base = BASE.get(shot, "face")
        require(all(cameras[shot][k] == cameras[base][k] for k in ("eye", "target", "fov")),
                key+"/"+shot+" camera drift")
        diff = np.abs(images[shot].astype(np.int16) - images[base])
        changed = int((diff.max(axis=2) > 3).sum())
        require(diff.max() == 0 if shot == "reset" else changed > 0,
                key+"/"+shot+" pixel change/reset failed")
        motion[shot] = dict(reference=base, changed_pixels_gt3=changed, mae_rgb8=float(diff.mean()),
                            max_rgb8=int(diff.max()))
    require(len(set(hashes.values())) == len(hashes)-int("reset" in hashes), key+" duplicate image")
    return dict(adapter=report["adapter"], backend=report["backend"], passed=True,
                recipe_sha256=digest(root/(key+".age3d.at")), size=list(size), ssaa=ssaa,
                png_sha256=hashes, shots=stats, motion=motion)


def verify(root):
    meta = load(root/"metadata.json")
    config = load(root/"revision.at")
    require(meta["settings_sha256"] == digest(root/"revision.at"), "settings mismatch")
    require(set(meta["people"]) == set(ADULTS+AGES), "incomplete actor set")
    result = dict(meshes={}, reports={}, review="pending", frame_count=0,
                  settings_sha256=meta["settings_sha256"], tool_sha256=meta["tool_sha256"])
    for key in (*ADULTS, *AGES, *GROUPS):
        if key not in GROUPS:
            result["meshes"][key] = person(root, key, meta["people"][key], config["people"][key])
        row = frames(root, key, meta["ssaa"], ["lineup"] if key in GROUPS else VIEWS)
        result["reports"][key] = row
        result["frame_count"] += len(row["png_sha256"])
    require(result["frame_count"] == 146, "expected 144 individual shots and two groups")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--write", action="store_true", help="Create verification.json once")
    args = parser.parse_args()
    report = verify(args.root)
    record = args.root/"verification.json"
    if args.write:
        encoded = json.dumps(report, indent=2, sort_keys=True, allow_nan=False)
        with record.open("x", encoding="utf-8") as stream:
            stream.write(encoded+"\n")
    elif record.exists():
        require(load(record) == report, "Verification record mismatch")
    print(report["frame_count"], "AGE frames checked", len(report["meshes"]), "GLBs")


if __name__ == "__main__":
    main()
