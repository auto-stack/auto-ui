"""Offline fitting for the Anny / HM08 comparison arm of AGE Human M1.

Only MPFB2's registered head morphs change identity. FaceUnits supplies
expression controls separately. This module never interprets FLAME data.
All input and output vertices use metres with +Y up and +Z forward.
"""
from __future__ import annotations

import argparse
import gzip
from hashlib import sha256
import json
from pathlib import Path
from zipfile import ZipFile

import numpy as np
from scipy.optimize import least_squares

import cn_check

HERE = Path(__file__).resolve().parent
OUT = HERE.parents[2] / "artifacts" / "age-human-m1"
WHEEL = OUT / "deps/anny/anny-0.6.2-py3-none-any.whl"
WHEEL_SUM = "bad70bdc2be0dfa9880d60129c3a1339678f08f493184f637dc2825c3e27b8d2"
N = 13380
# Ordered x-negative then x-positive. Same labels as AGE native/rim.rs
# and native/oral.rs, in the unmodified MPFB body vertex numbering.
TOP = np.array([
    [66,63,102,60,57,54,1,0,6,9,12,15,18,21],
    [6850,6847,6886,6844,6841,6838,6785,6784,6790,6793,6796,6799,6802,6805]])
BOTTOM = np.array([
    [66,69,72,53,5080,50,47,44,41,36,33,30,5078,27,24,21],
    [6850,6853,6856,6837,11695,6834,6831,6828,6825,6820,6817,6814,11693,6811,6808,6805]])
EYE_LOOP = np.column_stack((TOP, BOTTOM[:, -2:0:-1]))
LIP_LOOP = np.array([
    520,7267,7268,7261,7262,11962,7263,7181,7180,7196,10399,7194,7195,10376,
    7205,7206,7266,7265,7264,523,517,518,519,446,445,3708,435,434,3731,436,
    420,421,516,5360,515,514,522,521])
FIXED = {"subnasale": 5072, "gnathion":780, "glabella": 237, "nasion": 132,
         "tragion": [5478,12077]}
FIT = ("head_breadth_mm", "head_height_mm", "ipd_mm", "alare_mm", "lower_face_mm")
CHANNELS = ("head-scale-horiz", "head-scale-vert", "chin-height",
            "eye-trans", "nose-width3", "nose-scale-horiz",
            "chin-prognathism", "nose-scale-vert")


def read_source(wheel):
    """Read numeric target data directly. Do not run third-party scripts."""
    if sha256(wheel.read_bytes()).hexdigest() != WHEEL_SUM:
        raise ValueError("expected the pinned Anny 0.6.2 wheel")
    with ZipFile(wheel) as z:
        base = np.array([line.split()[1:4] for line in
                         z.read("anny/data/mpfb2/3dobjs/base.obj").splitlines()
                         if line.startswith(b"v ")], float) * .1

        def displacement(name):
            path, = [p for p in z.namelist() if p.endswith(("/"+name+".target.gz",
                                                             "/"+name+".target"))]
            data = z.read(path)
            if path.endswith(".gz"):
                data = gzip.decompress(data)
            rows = np.loadtxt(data.splitlines())
            delta = np.zeros_like(base)
            delta[rows[:, 0].astype(int)] = rows[:, 1:] * .1  # decimetres to metres
            return delta[:N]

        def morph(name, positive):
            if name == "eye-trans":
                suffix = "out" if positive else "in"
                return sum(displacement(side+"-eye-trans-"+suffix) for side in ("l","r"))
            return displacement(name + ("-incr" if positive else "-decr"))

        controls = np.stack([[morph(k, s) for k in CHANNELS] for s in [False, True]])
        lift = displacement("head-trans-up")
        actions = {k: displacement(k) for k in ("jawOpen", "mouthSmileLeft", "mouthSmileRight")}
    return base[:N], controls, lift / lift[:, 1].max(), actions


def regions(base):
    """Named topology regions selected once on the original MakeHuman cage."""
    x, y, z = (base * 1000).T
    # Exclude ears from head breadth. Limit nose and chin to the actual skin,
    # not the internal nasal septum, teeth surface, or submental neck.
    return {
        "breadth": np.flatnonzero(y > 764),
        "face": np.flatnonzero((y > 699) & (y < 733) & (z > 68)),
        "occiput": np.flatnonzero((y > 650) & (z < 0)),
        "alare": np.array([5056,337,284,340,11673,7099,7053,7102]),
        "tip": np.array([294,5054,297,302]),
    }


def pupils(v):
    """Forward gaze pupil estimate via midpoints of opposed eyelid corners."""
    return v[TOP[:, [0, -1]]].mean(axis=1)


def measure(v, roi):
    """Primary observables only. No access to the withheld references."""
    p = v * 1000.
    # Use a fixed material point on the inferior chin. Searching for the lowest
    # vertex can jump several rings onto the underside of the mandible.
    gn = p[FIXED["gnathion"]]
    ipd = np.linalg.norm(np.diff(pupils(p),axis=0))
    return dict(zip(FIT, [np.ptp(p[roi["breadth"], 0]), p[:,1].max()-gn[1], ipd,
                          np.ptp(p[roi["alare"], 0]), np.linalg.norm(p[FIXED["subnasale"]]-gn)]))


def check_measures(v, roi):
    """Measurements reserved for evaluation. These never enter fitting."""
    p = v * 1000.
    posterior = p[roi["occiput"], 2].min()
    return {
        "face_width_mm": np.ptp(p[roi["face"], 0]),
        "profile_depth_mm": p[roi["tip"], 2].max() - posterior,
        "glabella_depth_mm": p[FIXED["glabella"], 2] - posterior,
        "nasion_depth_mm": p[FIXED["nasion"], 2] - p[FIXED["tragion"], 2].mean(),
    }


def fitted(v, target, source):
    """Bounded least squares, with a penalty for departing from the input."""
    base, controls, lift, _ = source
    roi = regions(base)
    goal = np.array([target[k] for k in FIT])
    if v.shape != (N, 3) or not np.isfinite(v).all() or not np.isfinite(goal).all():
        raise ValueError("invalid geometry or nonfinite targets")
    if set(target) != set(FIT) or np.any(goal <= 0):
        raise ValueError("expected five positive head dimensions")
    crown = v[:,1].max()
    axes = np.concatenate(controls, axis=0).reshape(2*len(CHANNELS), -1)

    def deform(a):
        coefs = np.r_[np.maximum(-a, 0), np.maximum(a, 0)]
        u = v + (coefs @ axes).reshape(N,3)
        # Re-anchor the crown with the authored head translation. This leaves
        # the clavicles, torso, feet and standing-height constraint untouched.
        return u + (crown-u[:,1].max()) * lift

    def residual(a):
        got = np.array(list(measure(deform(a), roi).values()))
        return np.r_[got-goal, .7*a]

    result = least_squares(residual, np.zeros(len(CHANNELS)), bounds=(-1.,1.), max_nfev=80)
    if not result.success:
        raise RuntimeError(result.message)
    return deform(result.x), dict(zip(CHANNELS, result.x))


def eyes(v):
    """Approximate display globes fitted behind the lid rim; no measured iris data."""
    centers = pupils(v)
    centers[:, 1] = v[TOP[:,6],1]*.5 + v[BOTTOM[:,7],1]*.5
    ring = v[EYE_LOOP]
    radii = np.maximum(.0125, np.ptp(ring[:,:,0],axis=1)*.56)
    inset = np.sqrt(np.maximum(0.,radii[:,None]**2 -
                                ((ring[:,:,:2]-centers[:,None,:2])**2).sum(axis=2)))
    centers[:,2] = np.min(ring[:,:,2]-inset,axis=1) - .0004
    return centers, radii


def outputs(v, faces, source):
    base, _, lift, actions = source
    centers, radii = eyes(v)
    opened = v + .4*actions["jawOpen"]
    smile = v + .35*(actions["mouthSmileLeft"]+actions["mouthSmileRight"])
    return dict(v=v, mouth=opened, smile=smile, faces=faces, eyes=centers,
                eye_radius=radii, eye_loop=EYE_LOOP, lip_loop=LIP_LOOP,
                indices=np.flatnonzero(lift[:,1]>0), neck_blend=lift[:,1],
                backend=np.asarray("anny-0.6.2-hm08"))


def difference(result, target):
    return {k: result[k]-x for k,x in target.items()}


def run(data_file, body_dir, out_dir, wheel=WHEEL):
    source = read_source(wheel)
    roi = regions(source[0])
    data = cn_check.load(data_file)
    cn_check.verify(data)
    body_report = cn_check.load(body_dir/"fit.json")
    ref_hash = sha256(data_file.read_bytes()).hexdigest()
    if body_report["sample_sha256"] != ref_hash:
        raise ValueError("body references differ from head references")
    out_dir.mkdir(parents=True,exist_ok=True)
    report = {"model":"Anny 0.6.2 MPFB2 / FaceUnits, HM08 order, no FLAME",
              "wheel_sha256": WHEEL_SUM, "data_sha256":ref_hash,
              "regions":{k:a.tolist() for k,a in roi.items()}, "anchors":FIXED, "cases":{}}
    ref_age = data["sources"]["holdout"]["age_range_years"]
    for name, case in data["cases"].items():
        body_path = body_dir/(name+".npz")
        body_hash = sha256(body_path.read_bytes()).hexdigest()
        record = body_report["cases"][name]
        if not record["accepted"] or body_hash != record["sha256"]:
            raise ValueError("missing or stale body calibration: "+name)
        with np.load(body_path, allow_pickle=False) as body:
            v = body["v"][:N].astype(float)
            faces = body["faces"].astype(int)
        if faces.min() != 0 or faces.max() != N-1 or v[1,0] >= 0 or v[297,2] <= v[5389,2]:
            raise ValueError("expected MPFB2 body order, +Y up and +Z forward")
        sex = case["sex"]
        goal = data["head"][sex]["fit"]
        u, coefs = fitted(v, goal, source)
        out = outputs(u, faces, source)
        fit = measure(u,roi)
        check = check_measures(u,roi)
        norm = np.linalg.norm(u-v,axis=1)
        row = {"source_body_sha256":body_hash,
               "controls":coefs,"before_mm":measure(v,roi),"goal_mm":goal,"fit_mm":fit,
               "fit_residual_mm":difference(fit,goal),"withheld_mm":check,
               "withheld_residual_mm":difference(check,data["head"][sex]["check"]),
               "height_drift_mm":float(np.max(u[:,1])-np.max(v[:,1]))*1000,
               "unaffected_region_max_delta_mm":float(norm[out["neck_blend"]==0].max())*1000,
               "lip_aperture_mm":[np.linalg.norm(p[520]-p[523])*1000 for p in [u,out["mouth"]]]}
        if ref_age[0] <= case["age_years"] <= ref_age[1]:
            row["external_group_residual_mm"] = difference(check,data["holdout"][sex])
        report["cases"][name] = row
        row["max_abs_fit_mm"] = max(abs(val) for val in row["fit_residual_mm"].values())
        if row["max_abs_fit_mm"] > 1.0 or abs(row["height_drift_mm"]) > 0.1:
            raise ValueError(f"{name}: primary measurements outside the fixture budget")
        print(name, "fit max mm", round(row["max_abs_fit_mm"], 3),
              "withheld mm", {k:round(float(x),2) for k,x in row["withheld_residual_mm"].items()})
        path = out_dir/(name+".npz")
        np.savez_compressed(path, **out)
        row["output_sha256"] = sha256(path.read_bytes()).hexdigest()
    (out_dir/"head-report.json").write_text(json.dumps(report, indent=2, allow_nan=False)+"\n",
                                             encoding="utf-8")
    return report


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--data",type=Path,default=HERE/"cn-adults.at")
    cli.add_argument("--body-dir",type=Path,default=OUT/"body")
    cli.add_argument("--out",type=Path,default=OUT/"head")
    cli.add_argument("--wheel",type=Path,default=WHEEL)
    args = cli.parse_args()
    run(args.data, args.body_dir, args.out, args.wheel)
