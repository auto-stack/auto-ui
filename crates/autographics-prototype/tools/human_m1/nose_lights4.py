"""Calibrated AGE V4 lighting probes with a fixed 30° camera and V3 sampling windows."""
from argparse import ArgumentParser
from pathlib import Path
import shutil
from tempfile import TemporaryDirectory

import numpy as np

from bake import AGE, WORK, atom, call, write_json
from mv_measure import digest, read_json, rgb
from nose_lights import PHASES, metrics, regions, scene_for as studio
from nose_views import CENTRES, SIDE, VIEWS
from verify import require


# World-space vectors from the subject towards the sun. The last light
# grazes the right alar surface from behind its frontal plane, rather than
# shining along -Z straight through the skull. AGE normalizes each vector.
# Clear the 10 m wall tops at +/-9 m from an approximately 1.5 m high head.
DIRECTIONS = {"left":[-.64,.71,.30], "right":[.64,.71,.30],
              "top":[.12,.975,.10], "back":[.54,.72,-.40]}
RADIUS = .5
MAP_SIZE = 4096
MASK = "masks/000-00.png"


def scene_for(source, direction):
    # Retain the previous study's low camera, 1.75 white directional light
    # and 35% studio fill. Only direction changes across the four captures.
    scene = studio(source, "left")
    camera, = scene["shots"]
    camera["name"] = direction
    scene["environment"].update(sun=DIRECTIONS[direction], shadow_radius=RADIUS,
                                shadow_size=MAP_SIZE, shadow_center=list(camera["target"]))
    return scene


def copy_checked(src, dst):
    if not dst.exists():
        dst.parent.mkdir(parents=True, exist_ok=True)
        with src.open("rb") as f, dst.open("xb") as g:
            shutil.copyfileobj(f, g)
    require(digest(src) == digest(dst), f"Stale lighting input: {dst}")


def capture(folder, key, direction, scene, exe):
    recipe = folder/(direction+".age3d.at")
    if not recipe.exists():
        atom(exe, folder, direction, scene)
    record = folder/(direction+"-report.json")
    if record.exists():
        return
    with TemporaryDirectory(dir=folder) as scratch:
        out = Path(scratch)/"shot"
        report = call(exe, folder, "check", recipe.name, out, "--ssaa", 2, "--masks", "subjects")
        require(report["passed"] and report == read_json(out/"report.json"), "Failed AGE light pass")
        shot, = report["shots"]
        require(shot["subject_masks"] == {key:MASK}, "Unexpected mask path")
        # All directions must reproduce the same per-phase subject pass.
        # Store its bytes once at the path recorded by AGE for every shot.
        copy_checked(out/MASK, folder/MASK)
        name = direction+".png"
        copy_checked(out/name, folder/name)
        write_json(record, report)


def validate(root, key, phase, direction, exe, render=False):
    main = root/phase
    folder = root/"lights"/phase/key
    for file in (key+".glb", "stage.age3d.at"):
        src, dst = main/file, folder/file
        if render:
            copy_checked(src, dst)
        else:
            require(digest(src) == digest(dst), f"Lighting source mismatch: {dst}")
    scene = scene_for(read_json(main/(key+".json")), direction)
    if render:
        capture(folder, key, direction, scene, exe)
    recipe = folder/(direction+".age3d.at")
    require(read_json(folder/(direction+".json")) == scene, "Changed light parameters")
    require(digest(recipe) == digest(root/"lights"/"before"/key/recipe.name),
            "Paired light or camera differs")
    report_path = folder/(direction+"-report.json")
    report = read_json(report_path)
    live = call(exe, folder, "validate", recipe.name)
    require(report["passed"] and live["passed"] and report["stats"] == live["stats"],
            "Stale or failed lighting capture")
    shot, = report["shots"]
    camera, = live["shots"]
    target, = scene["shots"]
    for field in ("eye", "target", "fov", "time"):
        require(np.allclose(camera[field], target[field], rtol=0., atol=2.e-6), f"Changed camera {field}")
    name = direction+".png"
    require(shot["name"] == camera["name"] == direction and shot["file"] == name
            and not shot["inspection"]["failures"] and shot["subject_masks"] == {key:MASK}
            and shot["subjects"][key] > 0 and report["ssaa"] == 2 and report["size"] == [SIDE]*2
            and report["render_size"] == report["mask_size"] == [2*SIDE]*2,
            "Invalid light pass")
    low_mask = main/key/"masks"/f"{VIEWS.index('low'):03d}-00.png"
    mask_hash = digest(folder/MASK)
    require(mask_hash == digest(low_mask), f"{key} {phase}: changed 30° camera mask")
    original = read_json(main/key/"report.json")
    low, = [s for s in original["shots"] if s["name"] == "low"]
    require(shot["subjects"] == low["subjects"] and report["adapter"] == original["adapter"]
            and report["backend"] == original["backend"], "Subject coverage or device mismatch")
    image = rgb(folder/name)
    require(image.shape == (SIDE,SIDE,3), "Bad probe image")
    return image, dict(png_sha256=digest(folder/name), scene_sha256=digest(recipe),
                       mask_sha256=mask_hash, model_sha256=digest(folder/(key+".glb")),
                       report_sha256=digest(report_path), world_sha256=live["stats"]["sha256"],
                       backend=report["backend"], adapter=report["adapter"],
                       texture_bytes=report["stats"]["model_texture_bytes"])


def anchors(original):
    masks, info = regions(original)
    left, right = np.array(info["centres_px"])
    span = info["span_px"]
    cx, cy = .5*(left+right)
    y, x = np.indices(original.shape[:2])
    # Both wing windows are mirrored in the original shot. A rim highlight
    # may be narrower than the V3 circular wing sample, especially in backlight.
    for side, sign in (("left", -1.), ("right", 1.)):
        u, v = sign*(x-cx)/span, (y-cy)/span
        band = (u > .77) & (u < 1.03) & (v > -.23) & (v < .13)
        require(band.sum() > 100, "Invalid lateral alar window")
        masks[side] = band
        info["pixels"][side] = int(band.sum())
    return masks, info


def readings(image, masks):
    values = metrics(image, masks)
    luma = image.astype(float) @ np.array([.2126, .7152, .0722])
    for side, label in (("left","左"), ("right","右")):
        values[label+"翼缘亮度 P95"] = float(np.percentile(luma[masks[side]],95))
    return values


def run(root, exe=AGE, render=False):
    root, exe = Path(root).resolve(), Path(exe).resolve()
    record = root/"lighting.json"
    if render and record.exists():
        raise FileExistsError("Use --verify to read back existing V4 light probes")
    engine = digest(exe)
    output = {}
    for key in CENTRES:
        baseline = root/"before"/key/"low.png"
        masks, anchor = anchors(rgb(baseline))
        actor = output[key] = {}
        for direction in DIRECTIONS:
            values, records = {}, {}
            for phase in PHASES:
                image, records[phase] = validate(root, key, phase, direction, exe, render)
                values[phase] = readings(image, masks)
            require(all(records["before"][k] == records["after"][k] for k in ("backend","adapter")),
                    "Changed device")
            rows = [dict(label=name, unit="级/像素" if "梯度" in name else "级 / 255",
                         before=val, after=values["after"][name]) for name,val in values["before"].items()]
            note = ("仰视 30°。按 V3 原图固定采样窗，四个方向保持机位和光强。"
                    "亮度为截图加权灰度，差异包含造型与材质变化。")
            if direction == "back":
                note += " 主光从画面右后方掠过，重点看右翼缘与鼻孔边缘。"
            actor[direction] = dict(note=note, metrics=rows, records=records,
                                    source_sha256=digest(baseline), renderer_sha256=engine, anchor=anchor,
                                    sun=DIRECTIONS[direction], shadow_radius=RADIUS, shadow_size=MAP_SIZE,
                                    shadow_center=read_json(root/"lights"/"before"/key/(direction+".json"))
                                                  ["environment"]["shadow_center"])
            print(key, direction, " | ".join(f"{m['before']:.2f} -> {m['after']:.2f}" for m in rows),
                  flush=True)
        for phase in PHASES:
            shots = [s["records"][phase] for s in actor.values()]
            require(len({s["png_sha256"] for s in shots}) == len(DIRECTIONS), "Duplicate light pass")
            require(len({s["mask_sha256"] for s in shots}) == 1, "Inconsistent camera masks")
    if render:
        write_json(record, output)
    else:
        require(read_json(record) == output, "Changed V4 light evidence")
    return output


if __name__ == "__main__":
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("root", nargs="?", type=Path, default=WORK/"nose-v4")
    cli.add_argument("--exe", type=Path, default=AGE)
    cli.add_argument("--verify", action="store_true", help="Read-only audit of the 16 V4 light passes")
    args = cli.parse_args()
    run(args.root, args.exe, not args.verify)
