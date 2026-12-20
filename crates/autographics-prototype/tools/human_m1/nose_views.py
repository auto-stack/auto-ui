"""Paired AGE close-ups from one fixed, long-lens rig per registered M1 head."""
from argparse import ArgumentParser
from hashlib import sha256
import json
from math import atan, degrees
from pathlib import Path
import shutil

import numpy as np

from bake import AGE, WORK, atom, call, shot

# Midpoint of the old inner canthi and upper lip; depth behind the old tip.
# Never recenter or rescale the camera on the new nose.
CENTRES = {"f1": (0., 1.453, .134), "m1": (0., 1.575, .137)}
MACRO = (("front", 0, 0), ("left", 45, 0), ("profile", 90, 0),
         ("right", -45, 0), ("low", 0, -30), ("base", 0, -65))
PORTRAITS = ("face", "talk", "reset", "openprofile", "oblique", "fullprofile")
VIEWS = tuple(v[0] for v in MACRO) + PORTRAITS
SIDE = 768
# AGE asset shots permit vertical fields of view from 10 to 120 degrees.
DISTANCE = .457
SPAN = .080


def _read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def _copy_verified(source, destination):
    if not destination.exists():
        with source.open("rb") as src, destination.open("xb") as dst:
            shutil.copyfileobj(src, dst)
    if sha256(destination.read_bytes()).digest() != sha256(source.read_bytes()).digest():
        raise ValueError(f"Existing file differs from the frozen source: {destination}")


def world(source, key):
    scene = _read(source/(key+".json"))
    original = {v["name"]: v for v in scene["shots"]}
    centre = np.array(CENTRES[key])
    fov = degrees(2*atan(.5*SPAN/DISTANCE))
    frames = [dict(shot(name, az, el, centre, DISTANCE, fov), subjects=[key])
              for name, az, el in MACRO]
    frames.extend(dict(original["profile" if name=="fullprofile" else name], name=name)
                  for name in PORTRAITS)
    scene.update(width=SIDE, height=SIDE, shots=frames)
    # Oblique key for ridge and alar relief. Keep the same illumination on
    # the full-face views, including the jaw and neutral reset checks.
    key_light, fill, rim = scene["environment"]["lights"]
    key_light.update(position=[-2.45, 3., 1.53], energy=24., color=[1., .98, .95])
    fill.update(position=[1.85, 1.7, 1.73], energy=2.8, color=[.83, .89, 1.])
    rim.update(energy=12.)
    return scene


def render(root, key, phase, exe=AGE, previous=None):
    """Render the frozen old GLB, or a caller-supplied root/after/<key>.glb."""
    if key not in CENTRES or phase not in ("before", "after"):
        raise ValueError("Expected f1 or m1, before or after")
    root, exe = Path(root).resolve(), Path(exe).resolve()
    source, folder = root.parent/"multiview", root/phase
    folder.mkdir(parents=True, exist_ok=True)
    mesh, stage = key+".glb", "stage.age3d.at"
    if phase=="before":
        if previous is None:
            original=source/mesh
            expected=_read(source/"metadata.json")["people"][key]["sha256"]
        else:
            original=previous/"after"/mesh
            expected=_read(previous/"controls"/(key+".at"))["glb_sha256"]
        if sha256(original.read_bytes()).hexdigest()!=expected:
            raise ValueError("Source mesh changed")
        _copy_verified(original, folder/mesh)
    elif not (folder/mesh).is_file():
        raise FileNotFoundError(folder/mesh)
    _copy_verified(source/stage, root/stage)
    _copy_verified(root/stage, folder/stage)
    scene = world(source, key)
    if phase=="after" and _read(root/"before"/(key+".json")) != scene:
        raise ValueError("Paired views must use the original cameras and environment")
    output = folder/key
    if output.exists():
        raise FileExistsError(f"Preserving existing captures: {output}")
    atom(exe, folder, key, scene)
    recipe = key+".age3d.at"
    if phase=="after" and (folder/recipe).read_bytes() != (root/"before"/recipe).read_bytes():
        raise ValueError("Paired Atom scenes differ")
    call(exe, folder, "validate", recipe)
    report = call(exe, folder, "check", recipe, output, "--ssaa", 2, "--masks", "subjects")
    if not report["passed"] or tuple(s["name"] for s in report["shots"]) != VIEWS:
        raise ValueError(f"Incomplete inspection for {key}")
    for s in report["shots"]:
        if s["subjects"][key]<=0 or not (output/s["subject_masks"][key]).is_file():
            raise ValueError("Missing subject or mask for "+s["name"])
    if (output/"face.png").read_bytes() != (output/"reset.png").read_bytes():
        raise ValueError("Neutral face did not return after animation")
    return report


if __name__=="__main__":
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("phase", choices=("before", "after"))
    cli.add_argument("keys", nargs="*", default=list(CENTRES))
    cli.add_argument("--root", type=Path, default=WORK/"nose-v1")
    cli.add_argument("--exe", type=Path, default=AGE)
    cli.add_argument("--previous",type=Path,help="Use a previous nasal study as the baseline")
    args = cli.parse_args()
    for who in args.keys:
        result = render(args.root, who, args.phase, args.exe, args.previous)
        print(args.phase, who, result["backend"], result["adapter"], len(result["shots"]), flush=True)
